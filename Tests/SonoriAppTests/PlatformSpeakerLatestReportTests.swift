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
        for id in [a, b] { try store.save(AgentProfile(id: id, name: id.stableAgentID, voice: store.defaultVoice)) }
        let model = AppModel(store: store, housekeeping: false)
        let speaker = AgentIdentity.platformSpeaker("codex")
        XCTAssertNil(model.latestReportDate(speaker), "no reports yet → 暂无回报")
        let old = Date(timeIntervalSince1970: 1_000), new = Date(timeIntervalSince1970: 2_000)
        try store.receive(Report(nativeID: "b-new", agent: b, text: "newest from b", occurredAt: new), historical: true)
        try store.receive(Report(nativeID: "a-old", agent: a, text: "older from a", occurredAt: old), historical: true)
        XCTAssertEqual(model.latestReportDate(speaker), new)
        XCTAssertEqual(model.latestReport(speaker)?.nativeID, "b-new")
        XCTAssertEqual(model.latestReportDate(a), old, "sessions keep their own latest")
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
        let model = AppModel(store: store, housekeeping: false)
        try store.receive(Report(nativeID: "a", agent: inProject, text: "from project", occurredAt: Date(timeIntervalSince1970: 1_000)), historical: true)
        try store.receive(Report(nativeID: "b", agent: elsewhere, text: "elsewhere", occurredAt: Date(timeIntervalSince1970: 2_000)), historical: true)
        XCTAssertEqual(model.latestReport(project)?.nativeID, "a")
        XCTAssertEqual(model.latestReport(.platformSpeaker("codex"))?.nativeID, "b", "the platform row keeps only sessions without a project")

        ShellPreferences.shared.setPinned(true, for: project)
        defer { ShellPreferences.shared.setPinned(false, for: project) }
        let pins = try XCTUnwrap(store.retentionPins)
        XCTAssertTrue(pins.contains(inProject))
        XCTAssertFalse(pins.contains(elsewhere))
    }
}
