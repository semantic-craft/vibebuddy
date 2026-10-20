import XCTest
@testable import SonoriCore

@MainActor final class UnifiedPlatformVoiceTests: XCTestCase {
    private var folder: URL!
    private var url: URL { folder.appendingPathComponent("state.json") }
    private let platform = AgentIdentity.platformSpeaker("codex")
    private let qwen = VoiceProfile(voiceID: "longanlingxin", language: "ja-JP", provider: "qwen")
    private let minimax = LineupVoice(provider: "minimax", voiceID: "Japanese_DecisivePrincess", name: "Decisive Princess", language: "ja-JP")

    override func setUpWithError() throws {
        folder = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriUnified-\(UUID())")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        addTeardownBlock { [folder] in try? FileManager.default.removeItem(at: folder!) }
    }
    private func profile(_ id: AgentIdentity, in store: InboxStore) throws -> AgentProfile {
        try XCTUnwrap(store.snapshot.agents.first { $0.id == id })
    }
    private func makeStore() throws -> InboxStore {
        let store = try InboxStore(url: url)
        try store.updatePlatformDefaults(for: "codex") { $0.voice = qwen }
        try store.save(InboxStore.platformSpeakerProfile("codex", voice: store.defaultVoice))
        return store
    }

    func testBothEntrancesChangeTheSameVoiceAndSurviveReload() throws {
        let store = try makeStore()
        // The drawer's selection must immediately become the settings page's selection.
        try store.assignVoice(minimax, to: platform)
        XCTAssertEqual(store.snapshot.sourcePreferences?.defaults?["codex"]?.voice?.provider, "minimax")
        XCTAssertEqual(store.snapshot.sourcePreferences?.defaults?["codex"]?.voice?.voiceID, minimax.voiceID)
        // Selecting Qwen in settings must then replace the drawer's MiniMax selection.
        try store.updatePlatformDefaults(for: "codex") { $0.voice = qwen }
        XCTAssertEqual(store.resolvedProfile(try profile(platform, in: store)).voice.provider, "qwen")
        XCTAssertEqual(store.resolvedProfile(try profile(platform, in: store)).voice.voiceID, qwen.voiceID)
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.resolvedProfile(try profile(platform, in: reopened)).voice.voiceID, qwen.voiceID)
        try reopened.updatePlatformDefaults(for: "codex") { $0.voice = nil }
        XCTAssertEqual(reopened.resolvedProfile(try profile(platform, in: reopened)).voice.voiceID, reopened.defaultVoice.voiceID)
    }

    func testNewProjectsFollowPlatformUntilExplicitlyChanged() throws {
        let store = try makeStore()
        store.availableVoices = { [self.qwen, .init(voiceID: "another", language: "ja-JP", provider: "qwen")] }
        let ids = ["one", "two"].map { AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: $0) }
        for id in ids {
            let directory = folder.appendingPathComponent(id.stableAgentID)
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            try store.save(store.newProfile(id: id, name: id.stableAgentID, availableVoices: store.availableVoices?() ?? []))
            try store.assignProject(workingDirectory: directory.path, to: id)
            XCTAssertEqual(store.resolvedProfile(try profile(id, in: store)).voice.voiceID, qwen.voiceID)
        }
        try store.assignVoice(minimax, to: ids[0])
        try store.updatePlatformDefaults(for: "codex") { $0.voice?.voiceID = "changed" }
        XCTAssertEqual(store.resolvedProfile(try profile(ids[0], in: store)).voice.voiceID, minimax.voiceID)
        XCTAssertEqual(store.resolvedProfile(try profile(ids[1], in: store)).voice.voiceID, "changed")
        try store.setOverrides(false, for: store.speaker(of: ids[0]))
        XCTAssertEqual(store.resolvedProfile(try profile(ids[0], in: store)).voice.voiceID, "changed")
    }

    func testDrawerRateAndProjectFollowPreserveIndependentSettings() throws {
        let store = try makeStore()
        try store.adjustVoice(for: platform) { $0.rate = 0.7 }
        XCTAssertEqual(store.snapshot.sourcePreferences?.defaults?["codex"]?.voice?.rate, 0.7)
        let project = AgentIdentity.projectSpeaker("codex", project: "custom")
        var custom = AgentProfile(id: project, name: "Custom", voice: qwen.binding(minimax))
        custom.overridesDefaults = true; custom.voice.style = "sultry"
        var reading = ReadingSettings(); reading.language = .ja; custom.reading = reading
        try store.save(custom)
        try store.followPlatformVoice(for: project)
        let reopened = try InboxStore(url: url)
        let result = reopened.resolvedProfile(try profile(project, in: reopened))
        XCTAssertEqual(result.voice.voiceID, qwen.voiceID)
        XCTAssertEqual(result.voice.style, "sultry")
        XCTAssertEqual(result.reading?.language, .ja)
    }

    func testUpgradeChoosesSettingsVoiceAndDropsAutomaticButKeepsExplicitProject() throws {
        var snapshot = InboxSnapshot()
        snapshot.personaVoicesPinned = true
        var defaults = PlatformDefaults(); defaults.voice = qwen; defaults.automaticallySeparateVoices = true
        var prefs = SourcePreferences(); prefs.defaults = ["codex": defaults]; snapshot.sourcePreferences = prefs
        var speaker = AgentProfile(id: platform, name: "Codex", voice: qwen.binding(minimax))
        speaker.overridesDefaults = true; snapshot.agents.append(speaker)
        let following = AgentIdentity.projectSpeaker("codex", project: "following")
        var project = AgentProfile(id: following, name: "Following", voice: qwen)
        project.overridesDefaults = false; project.automaticVoice = .init(voiceID: "automatic", language: "ja-JP", provider: "qwen")
        snapshot.agents.append(project)
        let custom = AgentIdentity.projectSpeaker("codex", project: "custom")
        project.id = custom; project.name = "Custom"; project.voice = qwen.binding(minimax); project.overridesDefaults = true
        snapshot.agents.append(project)
        try JSONEncoder().encode(snapshot).write(to: url)
        let store = try InboxStore(url: url)
        XCTAssertEqual(store.resolvedProfile(try profile(platform, in: store)).voice.voiceID, qwen.voiceID)
        XCTAssertEqual(store.resolvedProfile(try profile(following, in: store)).voice.voiceID, qwen.voiceID)
        XCTAssertEqual(store.resolvedProfile(try profile(custom, in: store)).voice.voiceID, minimax.voiceID)
        // Reopening must not resurrect the old override or automatic assignment.
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.resolvedProfile(try profile(platform, in: reopened)).voice.voiceID, qwen.voiceID)
    }

    func testUpgradeKeepsDrawerVoiceWhenSettingsHaveNoSelection() throws {
        var snapshot = InboxSnapshot(); snapshot.personaVoicesPinned = true
        var speaker = AgentProfile(id: platform, name: "Codex", voice: qwen.binding(minimax))
        speaker.overridesDefaults = true; snapshot.agents = [speaker]
        try JSONEncoder().encode(snapshot).write(to: url)
        let store = try InboxStore(url: url)
        XCTAssertEqual(store.snapshot.sourcePreferences?.defaults?["codex"]?.voice?.voiceID, minimax.voiceID)
        XCTAssertEqual(store.resolvedProfile(try profile(platform, in: store)).voice.voiceID, minimax.voiceID)
    }
}
