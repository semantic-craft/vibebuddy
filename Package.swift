// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Sonori",
    platforms: [.macOS(.v14)],
    products: [.library(name: "SonoriAudio", targets: ["SonoriAudio"]),
               .library(name: "SonoriCore", targets: ["SonoriCore"]),
               .executable(name: "Sonori", targets: ["SonoriApp"])],
    targets: [
        .target(name: "SonoriAudio"),
        .systemLibrary(name: "CSQLite"),
        .target(name: "SonoriCore", dependencies: ["SonoriAudio", "CSQLite"], resources: [.copy("Personas")]),
        .executableTarget(name: "SonoriApp", dependencies: ["SonoriCore", "SonoriAudio"], resources: [.copy("Resources")]),
        .testTarget(name: "SonoriCoreTests", dependencies: ["SonoriCore"], resources: [.copy("Fixtures")]),
        .testTarget(name: "SonoriAppTests", dependencies: ["SonoriApp", "SonoriCore"]),
        .testTarget(name: "SonoriAudioTests", dependencies: ["SonoriAudio"]),
    ]
)
