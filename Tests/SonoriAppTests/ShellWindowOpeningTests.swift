import XCTest
@testable import SonoriApp

@MainActor final class ShellWindowOpeningTests: XCTestCase {
    func testExistingWindowIsFocusedWithoutCreatingAgain() {
        var turns: [@MainActor () -> Void] = []
        let coordinator = ShellWindowOpeningCoordinator { turns.append($0) }
        var events: [String] = []
        coordinator.open(id: "lineup", prepare: { events.append("prepare") }, focusExisting: {
            events.append("focus"); return true
        }, create: { XCTFail("Existing window must be reused") }, activate: { events.append("activate") })
        XCTAssertTrue(events.isEmpty)
        turns.removeFirst()()
        XCTAssertEqual(events, ["prepare"])
        turns.removeFirst()()
        XCTAssertEqual(events, ["prepare", "focus"])
        turns.removeFirst()()
        XCTAssertEqual(events, ["prepare", "focus", "activate"])
        XCTAssertTrue(turns.isEmpty)
    }

    func testRepeatedRequestsAndSynchronousReentryCreateOnlyOnce() {
        var turns: [@MainActor () -> Void] = []
        let coordinator = ShellWindowOpeningCoordinator { turns.append($0) }
        var creates = 0
        var activations = 0
        func request() {
            coordinator.open(id: "lineup", prepare: { request() }, focusExisting: { false }, create: {
                creates += 1
                request()
            }, activate: { activations += 1; request() })
        }
        for _ in 0..<100 { request() }
        XCTAssertEqual(turns.count, 1)
        turns.removeFirst()()
        XCTAssertEqual(creates, 0)
        turns.removeFirst()()
        XCTAssertEqual(creates, 1)
        XCTAssertEqual(activations, 0)
        turns.removeFirst()()
        XCTAssertEqual(activations, 1)
        XCTAssertTrue(turns.isEmpty)
        request()
        XCTAssertEqual(turns.count, 1, "A later user request is accepted after completion")
    }

    func testWindowLookupOccursAfterDeferralAndDifferentWindowsAreIndependent() {
        var turns: [@MainActor () -> Void] = []
        let coordinator = ShellWindowOpeningCoordinator { turns.append($0) }
        var windowExists = false
        var focused = 0
        var settingsOpened = 0
        coordinator.open(id: "lineup", prepare: {}, focusExisting: {
            focused += 1; return windowExists
        }, create: { XCTFail("Window appeared while waiting; do not create again") }, activate: {})
        coordinator.open(id: AXID.settingsWindow, prepare: {}, focusExisting: { false }, create: {
            settingsOpened += 1
        }, activate: {})
        windowExists = true
        while !turns.isEmpty { turns.removeFirst()() }
        XCTAssertEqual(focused, 1)
        XCTAssertEqual(settingsOpened, 1)
    }
}
