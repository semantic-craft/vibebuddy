import XCTest
@testable import SonoriApp
@testable import SonoriCore

@MainActor final class PlatformSpeakerLatestReportTests: XCTestCase {
    func testUntimestampedCursorTurnUsesReceiptForLatestWithoutInventingSourceTime() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriCursorLatest-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let id = AgentIdentity(source: "cursor", accountScope: "fixture", stableAgentID: "fixture")
        try store.save(AgentProfile(id: id, name: "fixture", voice: store.defaultVoice))
        let now = Date()
        let older = Report(nativeID: "older", agent: id, text: "older fixture", occurredAt: now.addingTimeInterval(-60))
        try store.receive(older, historical: true)
        let data = Data("{\"role\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"new fixture\"}]}}\n{\"type\":\"turn_ended\"}\n".utf8)
        let fresh = try XCTUnwrap(CursorSource.parse(data, identity: id, modifiedAt: now, now: now).reports.first)
        try store.receive(fresh, historical: true)
        let model = AppModel(store: store, startMonitoring: false)
        XCTAssertEqual(model.latestReport(id)?.id, fresh.id)
        XCTAssertEqual(model.latestReportDate(id), now)
        XCTAssertEqual(model.latestReport(id.platformSpeakerID)?.id, fresh.id)
        XCTAssertEqual(model.latestReportDate(id.platformSpeakerID), now)
        XCTAssertEqual(model.latestReport(id)?.occurredAt, Date(timeIntervalSince1970: 0))
    }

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

    /// #176: a project speaker row shows its own sessions' newest report, and pinning it keeps their history.
    func testProjectSpeakerRowAndPinCoverOnlyItsSessions() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriProjectLatest-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root.appendingPathComponent("app/.git"), withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let inProject = AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: "a")
        let elsewhere = AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: "b")
        for id in [inProject, elsewhere] { try store.save(AgentProfile(id: id, name: id.stableAgentID, voice: store.defaultVoice)) }
        try store.assignProject(workingDirectory: root.appendingPathComponent("app").path, to: inProject)
        let project = store.speaker(of: inProject)
        XCTAssertTrue(project.isProjectSpeaker)
        let model = AppModel(store: store, startMonitoring: false)
        try store.receive(Report(nativeID: "a", agent: inProject, text: "from project", occurredAt: Date(timeIntervalSince1970: 1_000)), historical: true)
        try store.receive(Report(nativeID: "b", agent: elsewhere, text: "elsewhere", occurredAt: Date(timeIntervalSince1970: 2_000)), historical: true)
        XCTAssertEqual(model.latestReport(project)?.nativeID, "a")
        XCTAssertEqual(model.latestReport(.platformSpeaker("codex"))?.nativeID, "b", "the platform row keeps only sessions without a project")

        ShellPreferences.shared.setPinned(true, for: project)
        defer { ShellPreferences.shared.setPinned(false, for: project) }
        let pins = try XCTUnwrap(store.retentionPins?())
        XCTAssertTrue(pins.contains(inProject))
        XCTAssertFalse(pins.contains(elsewhere))
    }
}
