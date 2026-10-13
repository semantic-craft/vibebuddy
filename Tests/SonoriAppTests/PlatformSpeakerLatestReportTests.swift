import XCTest
@testable import SonoriApp
@testable import SonoriCore

@MainActor final class PlatformSpeakerLatestReportTests: XCTestCase {
    func testSpeakerRowShowsNewestReportAcrossItsSessions() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriSpeakerLatest-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let a = AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: "a")
        let b = AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: "b")
        let bot = AgentIdentity(source: "grok-bot-cache", accountScope: "fixture", stableAgentID: "bot")
        for id in [a, b, bot] { try store.save(AgentProfile(id: id, name: id.stableAgentID, voice: store.defaultVoice)) }
        let model = AppModel(store: store, startMonitoring: false)
        let speaker = AgentIdentity.platformSpeaker("codex")
        XCTAssertNil(model.latestReportDate(speaker), "no reports yet → 暂无回报")
        let old = Date(timeIntervalSince1970: 1_000), new = Date(timeIntervalSince1970: 2_000)
        try store.receive(Report(nativeID: "b-new", agent: b, text: "newest from b", occurredAt: new), historical: true)
        try store.receive(Report(nativeID: "a-old", agent: a, text: "older from a", occurredAt: old), historical: true)
        try store.receive(Report(nativeID: "bot", agent: bot, text: "bot report", occurredAt: Date(timeIntervalSince1970: 3_000)), historical: true)
        XCTAssertEqual(model.latestReportDate(speaker), new)
        XCTAssertEqual(model.latestReport(speaker)?.nativeID, "b-new")
        XCTAssertEqual(model.latestReportDate(a), old, "sessions keep their own latest")
        XCTAssertNil(model.latestReportDate(.platformSpeaker("grok-bot-cache")), "Grok Bot is not merged")
        XCTAssertEqual(model.latestReportDate(bot), Date(timeIntervalSince1970: 3_000))
    }
}
