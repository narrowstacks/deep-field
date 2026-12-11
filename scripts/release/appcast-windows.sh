#!/bin/zsh
# Writes build/release-windows/appcast-windows.xml: the Windows app's one-item WinSparkle feed for
# this release, signed with the same EdDSA key as the Mac's (WinSparkle checks the signature with
# the public key built into the app). It ships as a release asset; the app reads
# https://github.com/narrowstacks/deep-field/releases/latest/download/appcast-windows.xml.
# The item has an installer per architecture, each marked with sparkle:os (windows-x64 or
# windows-arm64): WinSparkle takes the one built for its own architecture, so an x64 copy running
# emulated on Windows on Arm keeps getting the x64 installer.
# WinSparkle runs the installer with installerArguments once the wallpaper has quit.
# Env: SPARKLE_ED_PRIVATE_KEY, MARKETING_VERSION, SIGN_UPDATE (optional path).
set -euo pipefail
cd "${0:a:h}/../.."
VERSION="${MARKETING_VERSION:-$(tr -d '[:space:]' < VERSION)}"
SIGN="${SIGN_UPDATE:-.build/artifacts/sparkle/Sparkle/bin/sign_update}"
: "${SPARKLE_ED_PRIVATE_KEY:?set SPARKLE_ED_PRIVATE_KEY}"
ENCLOSURES=""
for ARCH in x64 arm64; do
  SETUP_NAME="DeepField-$VERSION-Windows-$ARCH.exe"
  SETUP="build/release-windows/$SETUP_NAME"
  [[ -f "$SETUP" ]] || { echo "error: $SETUP is missing" >&2; exit 1; }
  ATTRS=$(print -rn -- "$SPARKLE_ED_PRIVATE_KEY" | "$SIGN" --ed-key-file - "$SETUP")
  URL="https://github.com/narrowstacks/deep-field/releases/download/v$VERSION/$SETUP_NAME"
  ENCLOSURES+="
      <enclosure url=\"$URL\" sparkle:os=\"windows-$ARCH\" type=\"application/octet-stream\"
                 sparkle:installerArguments=\"/SILENT /SP- /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS\" $ATTRS />"
done
NOTES=$(scripts/release/notes.sh "$VERSION" | scripts/release/plain-notes.sh | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g')
# the Windows app compares its own version (VERSION) with sparkle:version
cat > build/release-windows/appcast-windows.xml <<XML
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Deep Field for Windows</title>
    <item>
      <title>Deep Field $VERSION</title>
      <pubDate>$(LC_ALL=C date -u "+%a, %d %b %Y %H:%M:%S +0000")</pubDate>
      <sparkle:version>$VERSION</sparkle:version>
      <sparkle:minimumSystemVersion>10.0.17763</sparkle:minimumSystemVersion>
      <description sparkle:format="plain-text">$NOTES</description>$ENCLOSURES
    </item>
  </channel>
</rss>
XML
echo "Wrote build/release-windows/appcast-windows.xml"
