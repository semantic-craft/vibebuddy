import XCTest
@testable import SonoriApp

/// Wording of the confirmations added before irreversible actions (#132).
@MainActor final class DestructiveConfirmationTests: XCTestCase {
    func testClearPendingStatesCountAndWhatIsKept() {
        let confirmation = DestructiveConfirmation.clearPending(count: 3)
        XCTAssertEqual(confirmation.title, "清空 3 条待播回报？")
        XCTAssertEqual(confirmation.message, "历史仍保留，正在播放的不受影响。")
        XCTAssertEqual(confirmation.confirmTitle, "清空")
    }

    func testDeleteKeyNamesServiceAndKeychain() {
        let confirmation = DestructiveConfirmation.deleteKey(service: "MiniMax")
        XCTAssertEqual(confirmation.title, "断开MiniMax并删除密钥？")
        XCTAssertTrue(confirmation.message.contains("从钥匙串删除MiniMax的密钥"))
        XCTAssertEqual(confirmation.confirmTitle, "断开并删除")
        XCTAssertEqual(DestructiveConfirmation.cancelTitle, "取消")
    }
}
