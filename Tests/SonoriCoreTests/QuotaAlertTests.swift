import XCTest
@testable import SonoriCore

final class QuotaAlertTests: XCTestCase {
    private let t0 = Date(timeIntervalSince1970: 1_000)
    private func r(_ pct: Double?, provider: String = "cursor", account: String = "a") -> QuotaReading {
        QuotaReading(provider: provider, account: account, remainingPct: pct, readAt: t0)
    }

    func testAlertsOnceBelowTenAndDoesNotRepeatOnFurtherDrop() {
        var t = QuotaAlertTracker()
        XCTAssertEqual(t.evaluate([r(50)], enabled: true), [])
        XCTAssertEqual(t.evaluate([r(9)], enabled: true), [r(9)])
        XCTAssertEqual(t.evaluate([r(5)], enabled: true), [])
        XCTAssertEqual(t.evaluate([r(1)], enabled: true), [])
    }

    func testExactlyTenDoesNotAlertAndRearmsAfterRecovery() {
        var t = QuotaAlertTracker()
        XCTAssertEqual(t.evaluate([r(10)], enabled: true), [])
        XCTAssertEqual(t.evaluate([r(9.9)], enabled: true).count, 1)
        XCTAssertEqual(t.evaluate([r(10)], enabled: true), [])
        XCTAssertEqual(t.evaluate([r(8)], enabled: true).count, 1)
    }

    func testDisabledNeverAlertsAndUnknownIsIgnored() {
        var t = QuotaAlertTracker()
        XCTAssertEqual(t.evaluate([r(3)], enabled: false), [])
        XCTAssertEqual(t.evaluate([r(nil)], enabled: true), [])
        XCTAssertEqual(t.evaluate([r(3)], enabled: true).count, 1, "enabling later still alerts once")
        XCTAssertEqual(t.evaluate([r(nil)], enabled: true), [], "unknown must not re-arm")
        XCTAssertEqual(t.evaluate([r(3)], enabled: true), [])
    }

    func testProvidersAndAccountsAreIndependent() {
        var t = QuotaAlertTracker()
        let out = t.evaluate([r(5, provider: "codex"), r(5, provider: "qwen"), r(5, provider: "qwen", account: "b")], enabled: true)
        XCTAssertEqual(out.count, 3)
    }

    func testStateSurvivesRestartViaCodable() throws {
        var t = QuotaAlertTracker()
        _ = t.evaluate([r(5)], enabled: true)
        var restored = try JSONDecoder().decode(QuotaAlertTracker.self, from: JSONEncoder().encode(t))
        XCTAssertEqual(restored.evaluate([r(4)], enabled: true), [])
    }

    func testMessageIsChinese() {
        XCTAssertEqual(QuotaAlertTracker.message(r(9.7, provider: "cursor")), "Cursor 额度只剩百分之9，低于百分之十。")
    }

    func testCodexParserUsesLatestRateLimitsAndWorstWindow() {
        let text = """
        {"type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":10.0,"resets_at":100}}}}
        {"type":"response_item","payload":{"text":"hi"}}
        {"type":"event_msg","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"used_percent":88.0,"window_minutes":10080,"resets_at":2000},"secondary":{"used_percent":93.5,"resets_at":1500},"credits":null}}}
        {"type":"event_msg","payload":{"type":"token_count","rate_limits":null}}
        """
        let q = CodexQuotaReader.parse(text, readAt: t0)
        XCTAssertEqual(q?.provider, "codex")
        XCTAssertEqual(q?.remainingPct ?? -1, 6.5, accuracy: 0.001)
        XCTAssertEqual(q?.resetsAt, Date(timeIntervalSince1970: 1500))
    }

    func testCodexParserReturnsNilWithoutData() {
        XCTAssertNil(CodexQuotaReader.parse("{\"a\":1}\nnot json", readAt: t0))
    }

    func testCodexReaderPicksNewestSessionFile() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let dir = root.appendingPathComponent("2026/10/15")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let old = dir.appendingPathComponent("old.jsonl"), new = dir.appendingPathComponent("new.jsonl")
        try #"{"rate_limits":{"primary":{"used_percent":50}}}"#.write(to: old, atomically: true, encoding: .utf8)
        try #"{"rate_limits":{"primary":{"used_percent":95}}}"#.write(to: new, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSince1970: 10)], ofItemAtPath: old.path)
        XCTAssertEqual(CodexQuotaReader.read(sessionsRoot: root, now: t0)?.remainingPct, 5)
        XCTAssertNil(CodexQuotaReader.read(sessionsRoot: root.appendingPathComponent("missing"), now: t0))
    }
}
