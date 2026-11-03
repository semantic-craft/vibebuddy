import XCTest
@testable import SonoriCore

@MainActor final class CindyHookTests: XCTestCase {
    private func payload() throws -> [String: Any] {
        let url = try XCTUnwrap(Bundle.module.url(forResource: "completions", withExtension: "json", subdirectory: "Fixtures/cindy"))
        let fixture = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
        return try XCTUnwrap(fixture["payload"] as? [String: Any])
    }
    private func decode(_ value: [String: Any]) throws -> HookCompletion {
        guard let completion = try HookPayload.decode(JSONSerialization.data(withJSONObject: value), agent: "cindy") else { throw HookFailure.missingCompletion }; return completion
    }
    func testCindyCompletionUsesExistingIntakeAndPlatformVoice() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("state.json"))
        let roots = SourceRoots(home: root, localScope: "fixture")
        let first = try decode(payload())
        XCTAssertEqual(first.phase, .finished)
        XCTAssertEqual(first.text, "已完成合成任务。")
        XCTAssertEqual(HookPayload.date("2026-11-03T08:00:00.000Z"), first.occurredAt)
        XCTAssertEqual(try HookIngest.receive(first, in: store, roots: roots), .disabled)
        try store.update { state in
            var prefs = SourcePreferences(); prefs.setEnabled(platform: "cindy", true)
            state.sourcePreferences = prefs
        }
        XCTAssertEqual(try HookIngest.receive(first, in: store, roots: roots, silent: true), .received(1))
        XCTAssertEqual(try HookIngest.receive(first, in: store, roots: roots), .duplicate)
        var second = try payload(); second["delivery_id"] = "another-delivery"
        XCTAssertEqual(try HookIngest.receive(decode(second), in: store, roots: roots, silent: true), .received(1))
        second["session_id"] = "another-session"
        XCTAssertEqual(try HookIngest.receive(decode(second), in: store, roots: roots, silent: true), .received(1))
        XCTAssertEqual(store.snapshot.reports.count, 3)
        XCTAssertTrue(store.snapshot.reports.allSatisfy { store.speaker(of: $0.agent) == .platformSpeaker("cindy") })
        try store.update { $0.sourcePreferences?.setEnabled(platform: "cindy", false) }
        second["delivery_id"] = "disabled-after-use"
        XCTAssertEqual(try HookIngest.receive(decode(second), in: store, roots: roots), .disabled)
        try store.update { $0.sourcePreferences?.setEnabled(platform: "cindy", true) }
        var conflict = try payload(); conflict["text"] = "Changed content"
        XCTAssertThrowsError(try HookIngest.receive(decode(conflict), in: store, roots: roots))
    }
    func testMalformedCindyDoesNotBecomeACompletion() throws {
        for (key, bad) in [("version", true as Any), ("version", 2), ("session_id", ""), ("delivery_id", ""), ("text", " \n"), ("timestamp", "not-a-date"), ("text", String(repeating: "x", count: 262145))] {
            var value = try payload(); value[key] = bad
            XCTAssertThrowsError(try decode(value), key)
        }
    }
}
