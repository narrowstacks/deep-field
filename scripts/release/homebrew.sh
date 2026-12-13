#!/usr/bin/env bash
# Writes the Homebrew cask for one release (scripts/release/homebrew/deep-field.rb with its version
# and checksums filled in) to stdout. The Release workflow pushes it to
# narrowstacks/homebrew-deep-field as Casks/deep-field.rb.
#
#   scripts/release/homebrew.sh VERSION SHA256SUMS.txt > deep-field.rb
#
# SHA256SUMS.txt is the release's own list (`sha256sum` lines), which names DeepField.dmg and the
# versioned Linux archives.
set -euo pipefail
VERSION="${1:?usage: homebrew.sh VERSION SHA256SUMS.txt}"
SUMS="$(realpath "${2:?usage: homebrew.sh VERSION SHA256SUMS.txt}")"
cd "$(dirname "$0")/../.."

sum() {
  local hash
  hash=$(awk -v f="$1" '{ n = $2; sub(/^\*/, "", n) } n == f { print $1 }' "$SUMS")
  [[ "$hash" =~ ^[0-9a-f]{64}$ ]] || { echo "error: no SHA-256 for $1 in $SUMS" >&2; exit 1; }
  echo "$hash"
}

MAC=$(sum DeepField.dmg)
X86=$(sum "DeepField-$VERSION-Linux-x86_64.tar.gz")
ARM=$(sum "DeepField-$VERSION-Linux-arm64.tar.gz")

# the template's opening comment is for this repo; the tap's copy says where it comes from
{
  echo "# Written by the Deep Field release workflow from scripts/release/homebrew/deep-field.rb in"
  echo "# narrowstacks/deep-field. Change it there: edits here are replaced at the next release."
  sed -e '1,/^cask /{/^#/d}' \
      -e "s/@VERSION@/$VERSION/g" -e "s/@SHA256_MAC@/$MAC/g" \
      -e "s/@SHA256_LINUX_X86_64@/$X86/g" -e "s/@SHA256_LINUX_ARM64@/$ARM/g" \
      scripts/release/homebrew/deep-field.rb
}
