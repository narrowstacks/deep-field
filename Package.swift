// swift-tools-version:5.10
import PackageDescription

let package = Package(
    name: "DeepField",
    platforms: [.macOS(.v14), .iOS(.v17), .tvOS(.v17)],
    products: [
        .library(name: "DeepFieldKit", targets: ["DeepFieldKit"]),
    ],
    dependencies: [
        .package(url: "https://github.com/sparkle-project/Sparkle", from: "2.10.1"),
    ],
    targets: [
        // The Rust core (crates/ffi/), linked as the static library scripts/build-core.sh builds into
        // target/apple; scripts/build-app.sh runs that first.
        .systemLibrary(name: "CDeepFieldCore", path: "crates/ffi/include"),
        // What any Apple platform's app shares: the core's Swift side, the config model and the
        // GPU layouts. It names no library path, so it compiles for iOS and tvOS without a Rust
        // build; the app that links it brings the core.
        .target(
            name: "DeepFieldKit",
            dependencies: ["CDeepFieldCore"],
            path: "Sources/DeepFieldKit"
        ),
        .executableTarget(
            name: "DeepField",
            dependencies: ["DeepFieldKit", .product(name: "Sparkle", package: "Sparkle"), "CDeepFieldCore"],
            path: "Sources/DeepField",
            linkerSettings: [
                // the app bundle carries Sparkle.framework in Contents/Frameworks
                .unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"]),
                .unsafeFlags(["-L\(Context.packageDirectory)/target/apple"]),
            ]
        )
    ],
    swiftLanguageVersions: [.v5]
)
