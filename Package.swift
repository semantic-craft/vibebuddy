// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Sonori",
    platforms: [.macOS(.v14)],
    products: [.library(name: "SonoriAudio", targets: ["SonoriAudio"]),
               .library(name: "SonoriUI", targets: ["SonoriUI"])],
    targets: [
        .target(name: "SonoriAudio"),
        .target(name: "SonoriUI", dependencies: ["SonoriAudio"]),
        .testTarget(name: "SonoriAudioTests", dependencies: ["SonoriAudio"]),
        .testTarget(name: "SonoriUITests", dependencies: ["SonoriUI", "SonoriAudio"])
    ]
)
