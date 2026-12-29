#!/usr/bin/env bash
# Packages Deep Field for Linux: build/release-linux/DeepField-<version>-Linux-<arch>.tar.gz, with
# arch x86_64 or arm64 (this machine's; the release builds each on a runner of that architecture).
#
#   scripts/release/linux.sh               # build the three programs with the dist profile, package
#   SKIP_BUILD=1 scripts/release/linux.sh  # reuse the last dist builds
#
# The archive holds one folder with deepfield, deepfield-wallpaper and deepfield-settings side by
# side (each finds the others there), the Earth maps beside them (where render-wgpu looks first),
# the license, a short README, and the app launcher entry and icon the Homebrew cask installs.
# Nothing is installed system-wide: `deepfield install` links the command into ~/.local/bin and
# `deepfield login on` writes the XDG autostart entry.
# Env: MARKETING_VERSION (defaults to VERSION).
set -euo pipefail
cd "$(dirname "$0")/../.."
REPO=$PWD
VERSION="${MARKETING_VERSION:-$(tr -d '[:space:]' < VERSION)}"
case "$(uname -m)" in
  x86_64) ARCH=x86_64 ;;
  aarch64 | arm64) ARCH=arm64 ;;
  *) echo "error: no Linux package for $(uname -m)" >&2; exit 1 ;;
esac
NAME="DeepField-$VERSION-Linux-$ARCH"
OUT=build/release-linux
STAGE="$OUT/$NAME"

step() { printf '==> %s\n' "$*"; }

if [[ "${SKIP_BUILD:-0}" != 1 ]]; then
  # the programs are the app crate's (crates/app/), over the Linux host crate (crates/linux/)
  step "Building deepfield and deepfield-wallpaper $VERSION for $ARCH"
  (cd crates/app && cargo build --profile dist --locked)
  # the Customize window keeps its own workspace (GPUI's tree stays out of the wallpaper's)
  step "Building deepfield-settings for $ARCH"
  (cd crates/customize && cargo build --profile dist --locked)
fi

step "Staging in $STAGE"
rm -rf "$STAGE" "$OUT/$NAME.tar.gz"
mkdir -p "$STAGE"
install -m 755 target/dist/deepfield target/dist/deepfield-wallpaper crates/customize/target/dist/deepfield-settings "$STAGE/"
cp -R Resources/Earth "$STAGE/Earth"
cp LICENSE "$STAGE/LICENSE"
install -m 644 crates/linux/assets/com.narrowstacks.DeepField.{desktop,png} "$STAGE/"
cat > "$STAGE/README.txt" <<TXT
Deep Field $VERSION for Linux ($ARCH)
https://github.com/narrowstacks/deep-field

Animated, pixel-dithered space scenes as your desktop wallpaper, on X11.

Keep these files together in one folder, anywhere you like, then:

  ./deepfield-wallpaper        start the wallpaper (its tray icon has the menu)
  ./deepfield customize        open the Customize window
  ./deepfield install          link the deepfield command into ~/.local/bin
  ./deepfield login on         start the wallpaper when you sign in
  ./deepfield help             everything else

It needs a Vulkan driver (Mesa's, or your GPU maker's) and an X11 session. The tray icon is a
StatusNotifierItem: KDE and most panels show it, and GNOME with the AppIndicator extension.
Saving videos uses ffmpeg, and the Save dialog uses zenity or kdialog, when they're installed.
TXT

# the staged copy reports the version this archive is for
REPORTED=$("$STAGE/deepfield" version)
[[ "$REPORTED" == "$VERSION" ]] || { echo "error: deepfield says $REPORTED, but this is $VERSION (rebuild without SKIP_BUILD)" >&2; exit 1; }

step "Packing $NAME.tar.gz"
# owned by root and dated by the commit, so the archive doesn't carry the runner's user or times
tar -C "$OUT" --owner=0 --group=0 --numeric-owner --sort=name \
  --mtime="@$(git -C "$REPO" log -1 --format=%ct)" -czf "$OUT/$NAME.tar.gz" "$NAME"
step "Wrote $OUT/$NAME.tar.gz ($(du -h "$OUT/$NAME.tar.gz" | cut -f1))"
