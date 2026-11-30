// swift-tools-version:5.10
import PackageDescription

let package = Package(
    name: "DeepField",
    platforms: [.macOS(.v14)],
    dependencies: [
        .package(url: "https://github.com/sparkle-project/Sparkle", from: "2.10.1"),
    ],
    targets: [
        // The Rust core (ffi/), linked as the static library scripts/build-core.sh builds into
        // target/apple; build.sh runs that first.
        .systemLibrary(name: "CDeepFieldCore", path: "ffi/include"),
        .executableTarget(
            name: "DeepField",
            dependencies: [.product(name: "Sparkle", package: "Sparkle"), "CDeepFieldCore"],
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
