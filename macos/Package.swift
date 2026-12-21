// swift-tools-version:5.9
import PackageDescription

// The SwiftUI app. All the real work (drives, images, writing, checksums, translations) is the
// Rust core, linked as a static library (`liboxiboot_core.a`, built by `macos/build-app.sh`).
// Pass its folder with `-Xlinker -L<dir>`.
let package = Package(
    name: "OxiBoot",
    platforms: [.macOS(.v13)],
    targets: [
        .target(name: "COxiBoot", path: "Sources/COxiBoot", publicHeadersPath: "include"),
        .executableTarget(
            name: "OxiBoot",
            dependencies: ["COxiBoot"],
            path: "Sources/OxiBoot",
            linkerSettings: [
                .linkedLibrary("oxiboot_core"),
                .linkedLibrary("iconv"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("Security"),
                .linkedFramework("SystemConfiguration"),
            ]
        ),
    ]
)
