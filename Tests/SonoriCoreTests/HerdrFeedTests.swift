import XCTest
@testable import SonoriCore

final class HerdrFeedTests: XCTestCase {
    func testSpeaksStartFinishAndWaitOncePerTurn() {
        var feed = HerdrFeed()
        feed.seed(pane: "w1:p1", agent: "pi", display: nil, status: .idle, cwd: nil, terminal: "t1")
        let start = feed.update(pane: "w1:p1", status: .working)
        XCTAssertEqual(start?.phase, .started)
        let wait = feed.update(pane: "w1:p1", status: .blocked)
        XCTAssertEqual(wait?.phase, .finished)
        XCTAssertEqual(wait?.text, "在等你确认。")
        XCTAssertNil(feed.update(pane: "w1:p1", status: .working), "resuming after an approval is the same turn")
        let done = feed.update(pane: "w1:p1", status: .done)
        XCTAssertEqual(done?.text, "完成了。")
        XCTAssertNil(feed.update(pane: "w1:p1", status: .idle), "viewing a finished pane is not a second finish")
        XCTAssertEqual(HerdrFeed.line(nativeID: try XCTUnwrap(wait?.nativeID), language: .english), "Waiting for your confirmation.")
    }

    func testAgentsWithTheirOwnHookAreLeftToIt() {
        for agent in ["claude", "codex", "agy", "grok", "dsh", "Claude"] { XCTAssertFalse(HerdrFeed.speaks(agent), agent) }
        for agent in ["pi", "opencode", "kimi", "qwen", "cursor"] { XCTAssertTrue(HerdrFeed.speaks(agent), agent) }
        var feed = HerdrFeed()
        feed.seed(pane: "w1:p2", agent: "codex", display: nil, status: .idle, cwd: nil, terminal: "t2")
        XCTAssertTrue(feed.followed.isEmpty)
        XCTAssertNil(feed.update(pane: "w1:p2", status: .working))
    }
}
