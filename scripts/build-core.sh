#!/bin/zsh
# Builds the Rust core's C interface (crates/ffi/) as the static library the Swift package links:
# target/apple/libdeepfield_ffi.a. scripts/build-app.sh runs it, and `just swift` runs it before a
# bare `swift build`.
#
# UNIVERSAL=1 builds arm64 and x86_64 into one library, for `swift build --arch arm64 --arch x86_64`.
set -euo pipefail
cd "${0:a:h}/.."

# Rust's default minimum macOS (11.0) is below the app's, so the objects link without warnings.
# Don't set MACOSX_DEPLOYMENT_TARGET here: it reaches the proc-macro builds too, and with it
# rustc 1.95 on macOS 27 writes proc-macro dylibs that dyld refuses to load.
OUT=target/apple
mkdir -p "$OUT"

if [[ "${UNIVERSAL:-0}" == 1 ]]; then
  LIBS=()
  for triple in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release --locked -p deepfield-ffi --target "$triple"
    LIBS+=("target/$triple/release/libdeepfield_ffi.a")
  done
  lipo -create "${LIBS[@]}" -output "$OUT/libdeepfield_ffi.a"
else
  cargo build --release --locked -p deepfield-ffi
  cp target/release/libdeepfield_ffi.a "$OUT/libdeepfield_ffi.a"
fi
