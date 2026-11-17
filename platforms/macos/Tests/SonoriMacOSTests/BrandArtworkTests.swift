import AppKit
import SwiftUI
import XCTest
@testable import SonoriMacOS

@MainActor
final class BrandArtworkTests: XCTestCase {
    func testAgentTilesRenderTheirOriginalAppArtwork() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test"]}"#)
        defer { bridge.shutdown() }
        let specs = Dictionary(uniqueKeysWithValues: bridge.snapshot.lineupWall.platforms.map { ($0.id, $0.brandTile) })
        let resources = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../Sources/SonoriMacOS/Resources")
        for platform in ["deepseek-harness", "antigravity", "grok-bot", "herdr"] {
            let artwork = try XCTUnwrap(NSImage(contentsOf: resources.appendingPathComponent("\(platform).icns")))
            let expected = Image(nsImage: artwork).resizable().interpolation(.high)
                .frame(width: 28, height: 28)
                .clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
            let spec = try XCTUnwrap(specs[platform], platform)
            let actual = BrandTileView(spec: spec, size: 28)
            XCTAssertEqual(try pixels(actual), try pixels(expected), platform)
        }
    }

    private func pixels(_ view: some View) throws -> Data {
        let renderer = ImageRenderer(content: view)
        renderer.scale = 2
        let image = try XCTUnwrap(renderer.nsImage)
        let bitmap = try XCTUnwrap(NSBitmapImageRep(data: try XCTUnwrap(image.tiffRepresentation)))
        return try XCTUnwrap(bitmap.representation(using: .png, properties: [:]))
    }

    func testSvgPathCacheAndFastHexColorParser() {
        let initialCount = SVGPathParser.cachedCount
        let customPath = "M 0 0 L 10 0 L 10 10 Z"
        let firstCustom = SVGPathParser.path(customPath)
        let countAfterCustom = SVGPathParser.cachedCount
        let secondCustom = SVGPathParser.path(customPath)
        XCTAssertEqual(countAfterCustom, initialCount + 1)
        XCTAssertEqual(SVGPathParser.cachedCount, countAfterCustom)
        XCTAssertEqual(firstCustom, secondCustom)
        XCTAssertFalse(firstCustom.isEmpty)

        let firstOpenAI = SVGPathParser.path(BrandPaths.openai)
        let countAfterOpenAI = SVGPathParser.cachedCount
        let secondOpenAI = SVGPathParser.path(BrandPaths.openai)
        XCTAssertEqual(SVGPathParser.cachedCount, countAfterOpenAI)
        XCTAssertEqual(firstOpenAI, secondOpenAI)
        XCTAssertFalse(firstOpenAI.isEmpty)

        let expectedBlue = Color(.sRGB, red: Double(0x3B) / 255.0, green: Double(0x5B) / 255.0, blue: Double(0x7C) / 255.0, opacity: 1)
        let fallbackColor = Color(.sRGB, red: 0.43, green: 0.42, blue: 0.39, opacity: 1)
        XCTAssertEqual(CalmNativeTheme.color(hex: "#3B5B7C"), expectedBlue)
        XCTAssertEqual(CalmNativeTheme.color(hex: "3B5B7C"), expectedBlue)
        XCTAssertEqual(CalmNativeTheme.color(hex: "  #3b5b7c\n"), expectedBlue)
        XCTAssertNotEqual(expectedBlue, fallbackColor)
        XCTAssertEqual(CalmNativeTheme.color(hex: "invalid-hex-value"), fallbackColor)
        XCTAssertEqual(CalmNativeTheme.color(hex: "#3B5B7"), fallbackColor)
        XCTAssertEqual(CalmNativeTheme.color(hex: "#3B5B7C9"), fallbackColor)
        XCTAssertEqual(CalmNativeTheme.color(hex: ""), fallbackColor)
        XCTAssertEqual(CalmNativeTheme.color(hex: "# 3B5B7C"), fallbackColor)
    }
}
