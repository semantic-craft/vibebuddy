import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class LiveChainAcceptanceTests: XCTestCase {
    func testReportPathNeedsValue() {
        XCTAssertEqual(LiveChainAcceptance.reportPath(["x", "--live-chain-acceptance", "/tmp/r.txt"]), "/tmp/r.txt")
        XCTAssertNil(LiveChainAcceptance.reportPath(["x", "--live-chain-acceptance"]))
        XCTAssertNil(LiveChainAcceptance.reportPath(["x"]))
    }
    func testErrorTypeNamesFailureWithoutDetails() {
        XCTAssertEqual(LiveChainAcceptance.errorType(TextProcessingFailure.rejected), "rejected")
        XCTAssertEqual(LiveChainAcceptance.errorType(TextProcessingFailure.missingKey), "missingKey")
    }
}
