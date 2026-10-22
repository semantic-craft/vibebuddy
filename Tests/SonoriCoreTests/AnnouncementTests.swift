import XCTest
@testable import SonoriCore

/// AgentVibes milestone ③: prefix phrase, one-time session introduction, muted projects.
@MainActor final class AnnouncementTests: XCTestCase {
    private let roots = SourceRoots(home: URL(fileURLWithPath: "/fixture"), localScope: "local:fixture")
    private var folder: URL!

    override func setUpWithError() throws {
        folder = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriAnnounce-\(UUID())").resolvingSymlinksInPath()
        try FileManager.default.createDirectory(at: folder.appendingPathComponent("sonori"), withIntermediateDirectories: true)
        addTeardownBlock { [folder] in try? FileManager.default.removeItem(at: folder!) }
    }
    private func store() throws -> InboxStore {
        let store = try InboxStore(url: folder.appendingPathComponent("state.json"))
        try store.update { $0.automatic = true; $0.paused = false }
        return store
    }
    private func hook(_ source: String = "codex", session: String, turn: String, started: Bool = false) throws -> HookCompletion {
        var fields: [String: Any] = ["hook_event_name": started ? "UserPromptSubmit" : "Stop", "session_id": session, "turn_id": turn,
                                     "cwd": folder.path + "/sonori", "timestamp": "2026-10-20T00:00:00Z"]
        fields[started ? "prompt" : "last_assistant_message"] = started ? "do it" : "Done \(turn)"
        return try XCTUnwrap(HookPayload.decode(JSONSerialization.data(withJSONObject: fields), agent: source))
    }
    private var project: AgentIdentity { .projectSpeaker("codex", project: "path:" + folder.path + "/sonori") }

    func testPrefixFollowsTheSpeakersOwnPhraseThenTheGlobalMode() {
        var speaker = AgentProfile(id: .projectSpeaker("claude-code", project: "p"), name: "Claude Code · sonori", voice: AgentProfile.defaultSystemVoice)
        var preferences = AnnouncementPreferences()
        XCTAssertEqual(SpeechPrefix.text(speaker: speaker, preferences: preferences), "Claude Code · sonori", "speaker name mode reads the project speaker, not the session")
        XCTAssertNil(SpeechPrefix.text(speaker: nil, preferences: preferences), "no speaker: the job's own name, as before")
        preferences.prefixMode = .platformProject
        XCTAssertEqual(SpeechPrefix.text(speaker: speaker, preferences: preferences), "Claude Code，sonori 项目")
        let platform = AgentProfile(id: .platformSpeaker("deepseek-harness"), name: "DeepSeek Harness", voice: AgentProfile.defaultSystemVoice)
        XCTAssertEqual(SpeechPrefix.text(speaker: platform, preferences: preferences), "DeepSeek Harness", "a platform speaker has no project")
        speaker.name = "后端"
        XCTAssertEqual(SpeechPrefix.text(speaker: speaker, preferences: preferences), "Claude Code，后端 项目", "a renamed speaker keeps its whole name")
        preferences.prefixMode = .custom
        XCTAssertNil(SpeechPrefix.text(speaker: speaker, preferences: preferences), "an empty custom phrase falls back to the name")
        preferences.customPrefix = " 小 X 报告 "
        XCTAssertEqual(SpeechPrefix.text(speaker: speaker, preferences: preferences), "小 X 报告")
        speaker.prefix = "沙拉说"
        XCTAssertEqual(SpeechPrefix.text(speaker: speaker, preferences: preferences), "沙拉说", "the speaker's own phrase wins")
        XCTAssertEqual(SpeechPrefix.introduction(name: "Codex", language: .japanese), "Codexです。")
    }

    func testTheIntroductionNamesTheSpeakerNotItsPersona() throws {
        let store = try store()
        store.personas = PersonaLibraryLoader.bundled()
        try store.setPersona("sajiao")
        try HookIngest.receive(hook(session: "s1", turn: "t1"), in: store, roots: roots)
        let job = try XCTUnwrap(store.snapshot.queue.first)
        XCTAssertEqual(job.voice.style, "sajiao", "the persona still shapes the voice")
        XCTAssertEqual(job.introduction, "我是Codex · sonori。", "the persona is heard, not announced")
    }

    func testASessionIntroducesItselfOnceAndTheIntroductionSurvivesASupersededStart() throws {
        let store = try store()
        try store.updateAnnouncements { $0.prefixMode = .platformProject }
        try HookIngest.receive(hook(session: "s1", turn: "t1", started: true), in: store, roots: roots)
        let start = try XCTUnwrap(store.snapshot.queue.first)
        XCTAssertEqual(start.prefix, "Codex，sonori 项目")
        XCTAssertEqual(start.introduction, "我是Codex · sonori。", "the first announcement names the speaker, not the prefix")
        // The result arrives while the start still waits: the start is dropped, so the result introduces.
        try HookIngest.receive(hook(session: "s1", turn: "t1"), in: store, roots: roots)
        XCTAssertEqual(store.snapshot.queue.map(\.phase), [nil])
        XCTAssertEqual(store.snapshot.queue.first?.introduction, "我是Codex · sonori。")
        try store.finish(try XCTUnwrap(store.snapshot.queue.first), state: .played)
        try HookIngest.receive(hook(session: "s1", turn: "t2"), in: store, roots: roots)
        XCTAssertNil(store.snapshot.queue.first?.introduction, "later turns only use the prefix")
        XCTAssertEqual(store.snapshot.queue.first?.prefix, "Codex，sonori 项目")
        try store.finish(try XCTUnwrap(store.snapshot.queue.first), state: .played)
        try HookIngest.receive(hook(session: "s2", turn: "t3"), in: store, roots: roots)
        XCTAssertNotNil(store.snapshot.queue.first?.introduction, "another session introduces itself")
        // A replay never introduces; the switch turns introductions off for new sessions.
        let played = try XCTUnwrap(store.snapshot.reports.first { $0.nativeID == "t2" })
        try store.finish(try XCTUnwrap(store.snapshot.queue.first), state: .played)
        try store.enqueue(played.id)
        XCTAssertNil(store.snapshot.queue.first?.introduction)
        try store.finish(try XCTUnwrap(store.snapshot.queue.first), state: .played)
        try store.updateAnnouncements { $0.introducesSessions = false }
        try HookIngest.receive(hook(session: "s3", turn: "t4"), in: store, roots: roots)
        XCTAssertNil(store.snapshot.queue.first?.introduction)
        // A speaker's own switch overrides the global one.
        try store.finish(try XCTUnwrap(store.snapshot.queue.first), state: .played)
        try store.setIntroducesSession(true, for: project)
        try HookIngest.receive(hook(session: "s4", turn: "t5"), in: store, roots: roots)
        XCTAssertNotNil(store.snapshot.queue.first?.introduction)
    }

    func testAMutedProjectKeepsItsReportsButQueuesNothingUntilRestored() throws {
        let store = try store()
        try HookIngest.receive(hook(session: "s1", turn: "t1"), in: store, roots: roots)
        XCTAssertEqual(store.snapshot.queue.count, 1)
        try store.finish(try XCTUnwrap(store.snapshot.queue.first), state: .played)
        try store.setMuted(true, speaker: project)
        try HookIngest.receive(hook(session: "s1", turn: "t2"), in: store, roots: roots)
        try HookIngest.receive(hook(session: "s9", turn: "t3"), in: store, roots: roots)
        XCTAssertTrue(store.snapshot.queue.isEmpty, "muted: nothing queued")
        XCTAssertEqual(store.snapshot.reports.filter { $0.nativeID == "t2" || $0.nativeID == "t3" }.map(\.playback), [.skipped, .skipped], "the reports are kept, marked skipped")
        XCTAssertTrue(try InboxStore(url: store.url).isMuted(project), "the mute is in state.json")
        try store.setMuted(false, speaker: project)
        try HookIngest.receive(hook(session: "s1", turn: "t4"), in: store, roots: roots)
        XCTAssertEqual(store.snapshot.queue.map(\.reportID), store.snapshot.reports.filter { $0.nativeID == "t4" }.map(\.id))
        XCTAssertFalse(try InboxStore(url: store.url).isMuted(project))
    }

    func testAnnouncementSettingsAndSpeakerPrefixPersistAndOldStateDecodes() throws {
        let store = try store()
        try HookIngest.receive(hook(session: "s1", turn: "t1"), in: store, roots: roots)
        try store.updateAnnouncements { $0.prefixMode = .custom; $0.customPrefix = "报告"; $0.introducesSessions = false }
        try store.setPrefix("  沙拉说 ", for: project)
        let reopened = try InboxStore(url: store.url)
        XCTAssertEqual(reopened.announcements.prefixMode, .custom)
        XCTAssertEqual(reopened.announcements.customPrefix, "报告")
        XCTAssertFalse(reopened.announcements.introducesSessions)
        XCTAssertEqual(reopened.snapshot.agents.first { $0.id == project }?.prefix, "沙拉说")
        try reopened.setPrefix("", for: project)
        XCTAssertNil(reopened.snapshot.agents.first { $0.id == project }?.prefix, "empty clears the override")
        // A state file from before this milestone has no `announcements`: defaults apply.
        let legacy = folder.appendingPathComponent("legacy.json")
        try Data(#"{"version":5,"agents":[],"reports":[],"queue":[],"paused":true,"automatic":true,"quietHoursEnabled":false,"quietStart":22,"quietEnd":8}"#.utf8).write(to: legacy)
        let old = try InboxStore(url: legacy)
        XCTAssertEqual(old.announcements, AnnouncementPreferences())
        XCTAssertTrue(old.announcements.introducesSessions)
    }

    func testTurnFinishSwitchOffAcknowledgesWithoutQueueing() throws {
        let store = try store()
        try store.setAnnouncesTurnFinish(false)
        XCTAssertEqual(.ignored, try HookIngest.receive(hook(session: "s1", turn: "t1"), in: store, roots: roots))
        XCTAssertTrue(store.snapshot.reports.isEmpty)
        XCTAssertEqual(.received(1), try HookIngest.receive(hook(session: "s1", turn: "t1", started: true), in: store, roots: roots), "starts still speak")
        XCTAssertFalse(try InboxStore(url: store.url).snapshot.sourcePreferences?.announcesTurnFinish ?? true)
    }
}
