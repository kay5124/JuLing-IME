// swift-tools-version: 5.10
import Foundation
import PackageDescription

let macosDir = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let repoRoot = macosDir.deletingLastPathComponent()
let rustLibDir: String = {
    if let custom = ProcessInfo.processInfo.environment["JULING_FFI_LIB_DIR"], !custom.isEmpty {
        return custom
    }
    let fm = FileManager.default
    let releaseDir = repoRoot.appendingPathComponent("native/target/release")
    if fm.fileExists(atPath: releaseDir.appendingPathComponent("libjuling_ffi.a").path) {
        return releaseDir.path
    }
    return repoRoot.appendingPathComponent("native/target/debug").path
}()

let package = Package(
    name: "JuLingIME",
    defaultLocalization: "zh-Hant",
    platforms: [
        .macOS(.v13),
    ],
    products: [
        .library(name: "JuLingModels", targets: ["JuLingModels"]),
        .library(name: "JuLingCore", targets: ["JuLingCore"]),
        .library(name: "CandidateUI", targets: ["CandidateUI"]),
        .library(name: "JuLingSettings", targets: ["JuLingSettings"]),
        .executable(name: "JuLing", targets: ["JuLingIME"]),
        .executable(name: "JuLingSettingsApp", targets: ["JuLingSettingsApp"]),
    ],
    targets: [
        .target(
            name: "CJuLingFFI",
            path: "Sources/CJuLingFFI",
            publicHeadersPath: "include"
        ),
        .target(
            name: "JuLingModels",
            path: "Sources/JuLingModels"
        ),
        .target(
            name: "JuLingCore",
            dependencies: [
                "CJuLingFFI",
                "JuLingModels",
            ],
            path: "Sources/JuLingCore",
            linkerSettings: [
                .unsafeFlags(["-L\(rustLibDir)", "-ljuling_ffi"]),
            ]
        ),
        .target(
            name: "CandidateUI",
            dependencies: [
                "JuLingModels",
            ],
            path: "Sources/CandidateUI"
        ),
        .target(
            name: "JuLingSettings",
            dependencies: [
                "JuLingModels",
            ],
            path: "Sources/JuLingSettings"
        ),
        .executableTarget(
            name: "JuLingIME",
            dependencies: [
                "JuLingModels",
                "JuLingCore",
                "CandidateUI",
            ],
            path: "Sources/JuLingIME",
            linkerSettings: [
                .linkedFramework("Carbon"),
                .linkedFramework("Cocoa"),
                .linkedFramework("InputMethodKit"),
            ]
        ),
        .executableTarget(
            name: "JuLingSettingsApp",
            dependencies: [
                "JuLingModels",
                "JuLingCore",
                "JuLingSettings",
            ],
            path: "Sources/JuLingSettingsApp"
        ),
        .testTarget(
            name: "JuLingCoreTests",
            dependencies: [
                "JuLingModels",
                "JuLingCore",
            ],
            path: "Tests/JuLingCoreTests"
        ),
        .testTarget(
            name: "CandidateUITests",
            dependencies: [
                "JuLingModels",
                "CandidateUI",
                "JuLingSettings",
            ],
            path: "Tests/CandidateUITests"
        ),
    ]
)
