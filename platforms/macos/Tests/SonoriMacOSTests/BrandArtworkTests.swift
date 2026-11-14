import AppKit
import SwiftUI
import XCTest
@testable import SonoriMacOS

@MainActor
final class BrandArtworkTests: XCTestCase {
    func testAgentTilesRenderTheirOriginalAppArtwork() throws {
        let resources = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .appendingPathComponent("../../Sources/SonoriMacOS/Resources")
        for platform in ["deepseek-harness", "antigravity", "grok-bot", "herdr"] {
            let artwork = try XCTUnwrap(NSImage(contentsOf: resources.appendingPathComponent("\(platform).icns")))
            let expected = Image(nsImage: artwork).resizable().interpolation(.high)
                .frame(width: 28, height: 28)
                .clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
            let actual = BrandTileView(spec: CalmNativeTheme.brandSpec(forPlatform: platform), size: 28)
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
}
