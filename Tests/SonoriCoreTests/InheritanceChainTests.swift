import XCTest
@testable import SonoriCore

/// #244: a project speaker follows its platform speaker's choice, else 设置 › 平台; automatic
/// separation only when the platform separates voices. #238: each field follows on its own.
@MainActor final class InheritanceChainTests: XCTestCase {
    private var folder: URL!
    private var store: InboxStore!
    private let platformDefault = VoiceProfile(voiceID: "eve", language: "ja-JP", provider: "grok")
    private let session = AgentIdentity(source: "codex", accountScope: "local:fixture", stableAgentID: "s1")
    private var project: AgentIdentity { .projectSpeaker("codex", project: "path:" + folder.appendingPathComponent("repo").path) }

    override func setUpWithError() throws {
        folder = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriChain-\(UUID())").resolvingSymlinksInPath()
        try FileManager.default.createDirectory(at: folder.appendingPathComponent("repo"), withIntermediateDirectories: true)
        addTeardownBlock { [folder] in try? FileManager.default.removeItem(at: folder!) }
        store = try InboxStore(url: folder.appendingPathComponent("state.json"))
        store.availableVoices = { ["eve", "ara", "luna"].map { VoiceProfile(voiceID: $0, language: "ja-JP", provider: "grok") } }
        // Separation off so the chain itself is under test; the first test turns it back to the platform policy.
        var defaults = PlatformDefaults(); defaults.voice = platformDefault; defaults.automaticallySeparateVoices = false
        try store.update { $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.defaults = ["codex": defaults] }
        let store = store!
        try store.save(following(.platformSpeaker("codex"), name: "Codex", voice: store.defaultVoice))
        try store.save(following(session, name: "s1", voice: store.defaultVoice))
    }
    private nonisolated func following(_ id: AgentIdentity, name: String, voice: VoiceProfile) -> AgentProfile {
        var profile = AgentProfile(id: id, name: name, voice: voice); profile.overridesDefaults = false; return profile
    }
    private func profile(_ id: AgentIdentity) throws -> AgentProfile { try XCTUnwrap(store.snapshot.agents.first { $0.id == id }) }

    func testProjectSpeakerFollowsPlatformDefaultUnlessThePlatformSeparatesVoices() throws {
        try store.assignProject(workingDirectory: folder.appendingPathComponent("repo").path, to: session)
        XCTAssertEqual(store.resolvedProfile(try profile(project)).voice.voiceID, "eve", "separation off: the new project speaker sounds like 设置 › 平台")
        XCTAssertEqual(store.voiceSource(of: try profile(project)), .platformDefault)
        XCTAssertNil(try profile(project).automaticVoice)
        // The platform policy (nil) separates project platforms; the next project gets a sibling-free voice and says so.
        try store.update { $0.sourcePreferences?.defaults?["codex"]?.automaticallySeparateVoices = nil }
        XCTAssertTrue(store.separatesVoices(for: "codex"))
        let other = AgentIdentity(source: "codex", accountScope: "local:fixture", stableAgentID: "s2")
        try FileManager.default.createDirectory(at: folder.appendingPathComponent("other"), withIntermediateDirectories: true)
        try store.save(following(other, name: "s2", voice: store.defaultVoice))
        try store.assignProject(workingDirectory: folder.appendingPathComponent("other").path, to: other)
        let second = try profile(.projectSpeaker("codex", project: "path:" + folder.appendingPathComponent("other").path))
        XCTAssertEqual(store.voiceSource(of: second), .automatic)
        XCTAssertNotEqual(store.resolvedProfile(second).voice.voiceID, "eve")
    }

    func testPlatformSpeakersOwnChoiceIsNamedAsTheSourceAndWinsOverPlatformDefault() throws {
        try store.assignProject(workingDirectory: folder.appendingPathComponent("repo").path, to: session)
        try store.assignVoice(LineupVoice(provider: "grok", voiceID: "luna", name: "Luna", language: "ja-JP"), to: .platformSpeaker("codex"))
        XCTAssertEqual(store.voiceSource(of: try profile(project)), .speaker(.platformSpeaker("codex")))
        XCTAssertEqual(store.resolvedProfile(try profile(project)).voice.voiceID, "luna")
        XCTAssertEqual(store.voiceSource(of: try profile(session)), .speaker(project), "a session names the speaker that voices it")
        try store.update { $0.sourcePreferences?.defaults?["codex"]?.voice?.voiceID = "ara" }
        XCTAssertEqual(store.resolvedProfile(try profile(project)).voice.voiceID, "luna", "the speaker's own choice outranks a later platform default")
        try store.setOverrides(false, for: .platformSpeaker("codex"))
        XCTAssertEqual(store.resolvedProfile(try profile(project)).voice.voiceID, "ara", "following again reaches the current platform default")
        XCTAssertEqual(store.voiceSource(of: try profile(project)), .platformDefault)
    }

    func testReadingAndRuleAreSetOnTheirOwnWhileTheVoiceKeepsFollowing() throws {
        try store.assignProject(workingDirectory: folder.appendingPathComponent("repo").path, to: session)
        var reading = store.resolvedProfile(try profile(project)).reading ?? ReadingSettings()
        try store.setReading(reading, for: project)
        XCTAssertEqual(try profile(project).overriddenFields, [], "choosing what it already inherits sets nothing")
        reading.language = .ja
        try store.setReading(reading, for: project)
        XCTAssertEqual(try profile(project).overriddenFields, [.reading])
        XCTAssertEqual(store.voiceSource(of: try profile(project)), .platformDefault, "a reading of its own leaves the voice following")
        try store.update { $0.sourcePreferences?.defaults?["codex"]?.voice?.voiceID = "ara" }
        XCTAssertEqual(store.resolvedProfile(try profile(project)).voice.voiceID, "ara")
        XCTAssertEqual(store.resolvedProfile(try profile(project)).reading?.language, .ja)
        var rule = MilestoneRule(); rule.announcement = .all
        try store.setMilestoneRule(rule, for: project)
        XCTAssertEqual(try profile(project).overriddenFields, [.reading, .rule])
        try store.adjustVoice(for: project) { $0.rate = 0.7 }
        XCTAssertEqual(try profile(project).overriddenFields, [.voice, .reading, .rule])
        XCTAssertEqual(store.voiceSource(of: try profile(project)), .own)
        try store.setOverrides(false, for: project)
        XCTAssertEqual(try profile(project).overriddenFields, [])
        XCTAssertEqual(store.resolvedProfile(try profile(project)).milestoneRule, MilestoneRule())
    }

    func testOldFollowingProfileDropsStaleFieldsOnLoad() throws {
        var stale = try profile(.platformSpeaker("codex"))
        var reading = ReadingSettings(); reading.language = .ja; stale.reading = reading
        var rule = MilestoneRule(); rule.announcement = .chimeOnly; stale.milestoneRule = rule
        try store.update { state in state.agents[state.agents.firstIndex { $0.id == stale.id }!] = stale }
        let reopened = try InboxStore(url: folder.appendingPathComponent("state.json"))
        let loaded = try XCTUnwrap(reopened.snapshot.agents.first { $0.id == .platformSpeaker("codex") })
        XCTAssertEqual(loaded.overriddenFields, [], "before #238 these fields were ignored on a following profile; they must not become overrides now")
    }
}
