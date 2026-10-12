// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Sonori",
    platforms: [.macOS(.v14)],
    products: [.library(name: "SonoriAudio", targets: ["SonoriAudio"]),
               .library(name: "SonoriUI", targets: ["SonoriUI"]),
               .library(name: "SonoriCore", targets: ["SonoriCore"]),
               .executable(name: "Sonori", targets: ["SonoriApp"])],
    targets: [
        .target(name: "SonoriAudio"),
        .systemLibrary(name: "CSQLite"),
        .target(name: "SonoriCore", dependencies: ["SonoriAudio", "CSQLite"]),
        .executableTarget(name: "SonoriApp", dependencies: ["SonoriCore", "SonoriUI"]),
        .testTarget(name: "SonoriCoreTests", dependencies: ["SonoriCore"], resources: [.copy("Fixtures")]),
        .testTarget(name: "SonoriAppTests", dependencies: ["SonoriApp", "SonoriCore"]),
        .target(name: "SonoriUI", dependencies: ["SonoriAudio"]),
        .testTarget(name: "SonoriAudioTests", dependencies: ["SonoriAudio"]),
        .testTarget(name: "SonoriUITests", dependencies: ["SonoriUI", "SonoriAudio"])
    ]
)
