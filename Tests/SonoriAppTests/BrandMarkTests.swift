import XCTest
import SonoriCore
@testable import SonoriApp

/// Cindy's mark is a bundled bitmap rather than a path, so the placeholder regression it
/// fixes (a grey dashed square everywhere Cindy appears) can only be caught here.
final class BrandMarkTests: XCTestCase {
    private let tileSizes = [Theme.Size.tile, Theme.Size.tileInline]

    func testCindyShowsItsBundledMarkInsteadOfThePlaceholder() {
        let mark = BrandMark.platform("cindy")
        XCTAssertNotEqual(mark.symbol, "app.dashed")
        XCTAssertEqual(mark.image, "cindy-mark")
        XCTAssertNil(mark.path, "the illustration cannot be reduced to one path")
        for size in tileSizes {
            XCTAssertNotNil(MarkImage.load("cindy-mark", size: size), "no bundled mark for the \(size)pt tile")
        }
    }

    func testCindyMarkHasBothDisplaySizesAtOneAndTwoTimes() {
        for size in tileSizes {
            guard let image = MarkImage.load("cindy-mark", size: size) else { return XCTFail("missing \(size)pt mark") }
            let pixels = image.representations.compactMap { ($0 as? NSBitmapImageRep)?.pixelsWide }.sorted()
            XCTAssertEqual(pixels, [Int(size), Int(size * 2)], "\(size)pt tile must draw a natively sized bitmap")
            XCTAssertEqual(image.size.width, size)
        }
    }

    func testEveryOtherPlatformKeepsItsPathOrSymbolForm() {
        for platform in Platform.all where platform.id != "cindy" {
            let mark = BrandMark.platform(platform.id)
            XCTAssertNil(mark.image, platform.id)
            XCTAssertTrue(mark.path != nil || mark.symbol != "app.dashed", platform.id)
        }
        XCTAssertEqual(BrandMark.provider("grok").image, nil)
        XCTAssertEqual(BrandMark.platform("fixture-unknown").symbol, "app.dashed")
    }

    func testMissingMarkResourceReportsNilSoTheTileCanFallBackToItsSymbol() {
        XCTAssertNil(MarkImage.load("fixture-missing-mark", size: Theme.Size.tile))
        XCTAssertNil(MarkImage.url("fixture-missing-mark", size: Theme.Size.tile))
    }
}
