import XCTest
@testable import SonoriApp

final class RelativeTimeLabelTests: XCTestCase {
    func testRelativeTimeUsesChineseUnits() {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        XCTAssertEqual(RelativeTimeLabel.text(for: now.addingTimeInterval(-43), relativeTo: now), "43秒钟前")
        XCTAssertEqual(RelativeTimeLabel.text(for: now.addingTimeInterval(-62_820), relativeTo: now), "17小时前")
    }
}
