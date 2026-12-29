import AppKit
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
        for platform in ["deepseek-harness", "antigravity", "herdr"] {
            let artwork = try XCTUnwrap(NSImage(contentsOf: resources.appendingPathComponent("\(platform).icns")))
            let expected = try pixels { bounds in
                NSBezierPath(roundedRect: bounds, xRadius: 7, yRadius: 7).addClip()
                NSGraphicsContext.current?.imageInterpolation = .high
                artwork.draw(in: bounds, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
            }
            let spec = try XCTUnwrap(specs[platform], platform)
            let actual = BrandTileView(spec: spec, size: 28)
            XCTAssertEqual(try pixels { actual.draw($0) }, expected, platform)
        }
    }

    private func pixels(_ draw: @escaping (NSRect) -> Void) throws -> Data {
        let size = NSSize(width: 28, height: 28)
        let image = NSImage(size: size, flipped: true) { rect in
            draw(rect)
            return true
        }
        return try XCTUnwrap(image.tiffRepresentation)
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

        let expectedBlue = NSColor(srgbRed: Double(0x3B) / 255.0, green: Double(0x5B) / 255.0, blue: Double(0x7C) / 255.0, alpha: 1)
        let fallbackColor = NSColor(srgbRed: 0.43, green: 0.42, blue: 0.39, alpha: 1)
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
