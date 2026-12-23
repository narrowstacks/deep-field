# Deep Field's commands (https://github.com/casey/just). `just` lists them with what each does.
# A recipe only names the script, cargo or swift command it runs, and each script still runs on its
# own, so CI and the release workflow run the same commands. A recipe marked [macos], [windows],
# [linux] or [unix] is listed only on that system.

set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["pwsh", "-NoLogo", "-NoProfile", "-Command"]

python := if os_family() == "windows" { "python" } else { "python3" }

# The binary the dev flags run on: SwiftPM's on the Mac (`just swift`; Sparkle needs
# DYLD_FRAMEWORK_PATH, set on the same line so no shell strips it), the port's elsewhere
# (`just port`).
bin := if os() == "macos" { "DYLD_FRAMEWORK_PATH=$PWD/.build/out/Products/Release .build/release/DeepField" } else if os() == "windows" { "target/release/deepfield.exe" } else { "target/release/deepfield" }
app := "build/DeepField.app"

# List the recipes
default:
    @just --list --unsorted

# ---------------------------------------------------------------------------------------------
# Build

# Build build/DeepField.app (UNIVERSAL=1 adds Intel, SIGNING_IDENTITY signs it)
[group('build')]
[macos]
app:
    scripts/build-app.sh

# Build the Rust core the Swift package links, into target/apple
[group('build')]
[macos]
core:
    scripts/build-core.sh

# Quick compile of the Mac app: the core, then `swift build` (no App Intents metadata)
[group('build')]
[macos]
swift: core
    swift build -c release

# Build the Windows and Linux programs, the Customize window's workspace too
[group('build')]
port *flags:
    cargo build --release {{ flags }}
    cd crates/customize && cargo build --release {{ flags }}

# Build both workspaces with dev.ps1 (-Run, -Test, -DevShaders, -DebugBuild)
[group('build')]
[windows]
dev *flags:
    & crates/windows/scripts/dev.ps1 {{ flags }}

# ---------------------------------------------------------------------------------------------
# Run

# Build the app and open it
[group('run')]
[macos]
run: app
    open {{ app }}

# Build everything and restart the wallpaper
[group('run')]
[windows]
run: (dev "-Run")

# Build everything and start the wallpaper
[group('run')]
[linux]
run: port
    target/release/deepfield-wallpaper

# Run the dev command line: just df --list-events
[group('run')]
df *flags:
    {{ bin }} {{ flags }}

# Render a scene's frame from the default settings
[group('run')]
snapshot scene out="out.png" size="1720x720" time="300" *flags:
    {{ bin }} --snapshot {{ out }} --defaults --scene {{ scene }} --size {{ size }} --time {{ time }} {{ flags }}

# Time every scene, or one, on this GPU (keep a frame under about 2 ms)
[group('bench')]
benchmark scene="" *flags:
    {{ bin }} --benchmark --defaults {{ if scene == "" { "" } else { "--scene " + scene } }} {{ flags }}

# ---------------------------------------------------------------------------------------------
# Generate

# Rewrite the GPU layouts and the Swift config fields from their one definition
[group('generate')]
gen:
    {{ python }} shaders/generate_layouts.py
    {{ python }} scripts/generate-config-fields.py

# Rewrite the expected WGSL and the core's golden frames
[group('generate')]
bless $DEEPFIELD_BLESS="1":
    cd crates/msl2wgsl && cargo test --test golden
    cargo test -p deepfield-core golden

# ---------------------------------------------------------------------------------------------
# Check

# The checks that need no build: generated files, source rules, release notes
[group('check')]
check: check-generated check-sources check-notes

# The fast checks on what this branch changed (the Stop hook in cloud sessions runs it)
[group('check')]
[unix]
check-changed:
    scripts/check-changed.sh

# The generated layouts and config fields are up to date
[group('check')]
check-generated:
    {{ python }} shaders/generate_layouts.py --check
    {{ python }} scripts/generate-config-fields.py --check

# Dev flags, calls into the core, DeepFieldKit's imports
[group('check')]
check-sources:
    {{ python }} scripts/check-dev-flags.py
    {{ python }} scripts/check-core-calls.py
    {{ python }} scripts/check-kit-imports.py
    {{ python }} scripts/check-em-dash.py

# CHANGELOG.md has a section for VERSION
[group('check')]
[unix]
check-notes:
    test -n "$(scripts/release/notes.sh)" || { echo "CHANGELOG.md has no section for $(cat VERSION)" >&2; exit 1; }

# Translate the Metal shaders to WGSL and validate them, then the translator's tests
[group('check')]
check-shaders:
    cd crates/msl2wgsl && cargo run --release --features check -- --check
    cd crates/msl2wgsl && cargo test --release --locked

# Clippy over the Rust workspace, warnings as errors
[group('check')]
lint:
    cargo clippy --locked --workspace --all-targets -- -D warnings

# The Rust workspace's tests and the A/B script's
[group('check')]
test:
    cargo test --release --locked --workspace --lib
    {{ python }} -m unittest scripts/bench/test_ab.py

# Type-check the Windows host from here
[group('check')]
[unix]
check-windows:
    cargo check --target x86_64-pc-windows-gnu

# The built bundle: Info.plist, arches, Sparkle, signature, App Intents metadata
[group('check')]
[macos]
check-bundle:
    #!/usr/bin/env bash
    set -euo pipefail
    plutil -lint {{ app }}/Contents/Info.plist
    if [[ "${UNIVERSAL:-0}" == 1 ]]; then archs="x86_64 arm64"; else archs=$(uname -m); fi
    test "$(lipo -archs {{ app }}/Contents/MacOS/DeepField)" = "$archs"
    test -d {{ app }}/Contents/Frameworks/Sparkle.framework
    codesign --verify --deep --strict {{ app }}
    {{ python }} scripts/check-app-intents.py {{ app }}

# The built app's config and schedule round trip through the Rust core
[group('check')]
[macos]
check-core:
    {{ app }}/Contents/MacOS/DeepField --check-core
    {{ app }}/Contents/MacOS/DeepField --check-schedule

# DeepFieldKit builds for the iOS and tvOS simulators
[group('check')]
[macos]
check-kit derived="build/kit":
    #!/usr/bin/env bash
    set -euo pipefail
    # xcodebuild's "Supported platforms for the buildables in the current scheme is empty" is
    # expected for a SwiftPM scheme; the object file is what proves the library compiled.
    for platform in iOS:iphonesimulator tvOS:appletvsimulator; do
      name=${platform%%:*} sdk=${platform#*:}
      xcodebuild build -scheme DeepFieldKit -destination "generic/platform=$name Simulator" \
        -derivedDataPath "{{ derived }}" -quiet
      obj="{{ derived }}/Build/Products/Debug-$sdk/DeepFieldKit.o"
      [[ -s "$obj" ]] || { echo "DeepFieldKit didn't build for the $name simulator: $obj is missing" >&2; exit 1; }
      echo "built $obj"
    done

# Per-scene reset, tilt and image settings, on plain configs
[group('check')]
[macos]
check-customization:
    {{ app }}/Contents/MacOS/DeepField --check-customization

# Render every scene with the Mac app and the port and compare what they hand the GPU
[group('check')]
[macos]
parity *flags:
    scripts/parity/compare.py {{ flags }}

# ---------------------------------------------------------------------------------------------
# Performance and media

# Compare two builds' speed with scripts/bench/ab.py
[group('bench')]
ab *flags:
    {{ python }} scripts/bench/ab.py {{ flags }}

# Rebuild the README and website media (needs ffmpeg; --skip-ui skips window shots)
[group('media')]
[macos]
media *flags:
    test -x {{ app }}/Contents/MacOS/DeepField || scripts/build-app.sh
    command -v ffmpeg >/dev/null || { echo "ffmpeg is required (brew install ffmpeg)" >&2; exit 1; }
    python3 Design/Brand/brand.py
    python3 Design/Brand/media.py {{ flags }}
    du -sh docs/media docs/site-assets

# ---------------------------------------------------------------------------------------------
# Release

# Print the changelog section for a version (default: VERSION)
[group('release')]
[unix]
notes version="":
    scripts/release/notes.sh {{ version }}

# Stage the Windows installer for one architecture (x64 or arm64)
[group('release')]
[windows]
package arch="x64":
    & crates/windows/scripts/package.ps1 -Arch {{ arch }}

# Build and pack the Linux archive, as the release does
[group('release')]
[linux]
package:
    scripts/release/linux.sh
