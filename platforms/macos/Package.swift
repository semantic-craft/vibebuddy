// swift-tools-version: 5.9
import Foundation
import PackageDescription

let packageDir = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let rustReleaseDir = packageDir.appendingPathComponent("../../target/release").standardized.path

let package = Package(
    name: "SonoriMacOS",
    platforms: [
        .macOS(.v14),
    ],
    products: [
        .library(
            name: "SonoriMacOS",
            targets: ["SonoriMacOS"]
        ),
        .executable(
            name: "Sonori",
            targets: ["Sonori"]
        ),
    ],
    targets: [
        .target(
            name: "CSonoriHostAPI",
            path: "Sources/CSonoriHostAPI",
            publicHeadersPath: "include"
        ),
        .target(
            name: "SonoriMacOS",
            dependencies: ["CSonoriHostAPI"],
            path: "Sources/SonoriMacOS",
            resources: [.process("Resources")],
            swiftSettings: [
                .enableUpcomingFeature("StrictConcurrency"),
            ],
            linkerSettings: [
                .unsafeFlags(["-L\(rustReleaseDir)", "-lsonori_host_api"]),
                .linkedFramework("AppKit"),
                .linkedFramework("Foundation"),
                .linkedFramework("Security"),
                .linkedFramework("NaturalLanguage"),
                .linkedFramework("AVFoundation"),
                .linkedFramework("AudioToolbox"),
                .linkedFramework("CloudKit"),
                .linkedFramework("ServiceManagement"),
            ]
        ),
        .executableTarget(
            name: "Sonori",
            dependencies: ["SonoriMacOS"],
            path: "Sources/Sonori",
            swiftSettings: [
                .enableUpcomingFeature("StrictConcurrency"),
            ],
            linkerSettings: [
                .unsafeFlags(["-L\(rustReleaseDir)", "-lsonori_host_api"]),
                .linkedFramework("AppKit"),
                .linkedFramework("Foundation"),
                .linkedFramework("Security"),
                .linkedFramework("NaturalLanguage"),
                .linkedFramework("AVFoundation"),
                .linkedFramework("AudioToolbox"),
                .linkedFramework("CloudKit"),
                .linkedFramework("ServiceManagement"),
            ]
        ),
        .testTarget(
            name: "SonoriMacOSTests",
            dependencies: ["SonoriMacOS"],
            path: "Tests/SonoriMacOSTests",
            swiftSettings: [
                .enableUpcomingFeature("StrictConcurrency"),
            ],
            linkerSettings: [
                .unsafeFlags(["-L\(rustReleaseDir)", "-lsonori_host_api"]),
            ]
        ),
    ]
)
