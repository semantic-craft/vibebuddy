import XCTest
@testable import SonoriApp

final class RelativeTimeLabelTests: XCTestCase {
    func testFutureAndFirstFiveSecondsAreJustNow() {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        for offset: TimeInterval in [86_400, 1, 0, -0.1, -4.999, -5] {
            XCTAssertEqual(RelativeTimeLabel.text(for: now.addingTimeInterval(offset), relativeTo: now), "刚刚")
        }
        XCTAssertEqual(RelativeTimeLabel.text(for: now.addingTimeInterval(-6), relativeTo: now), "6秒钟前")
    }

    func testRelativeTimeUsesChineseUnits() {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        XCTAssertEqual(RelativeTimeLabel.text(for: now.addingTimeInterval(-43), relativeTo: now), "43秒钟前")
        XCTAssertEqual(RelativeTimeLabel.text(for: now.addingTimeInterval(-62_820), relativeTo: now), "17小时前")
    }
}
