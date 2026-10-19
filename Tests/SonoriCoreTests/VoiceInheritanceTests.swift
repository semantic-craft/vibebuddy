import XCTest
@testable import SonoriCore

@MainActor final class VoiceInheritanceTests: XCTestCase {
    private func identity(_ id: String, source: String = "codex", scope: String = "fixture") -> AgentIdentity {
        .init(source: source, accountScope: scope, stableAgentID: id)
    }
    private let global = VoiceProfile(voiceID: "fixture-system", language: "zh-CN")
    private let platform = VoiceProfile(voiceID: "fixture-platform", language: "ja-JP", provider: "openai")

    func testOldSnapshotRetainsExplicitBindingsAndFrozenJobs() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let url = root.appendingPathComponent("inbox.json")
        let fixture = try XCTUnwrap(Bundle.module.url(forResource: "inbox-v2-m2", withExtension: "json", subdirectory: "Fixtures"))
        try Data(contentsOf: fixture).write(to: url)
        let store = try InboxStore(url: url)
        let old = store.snapshot
        XCTAssertTrue(old.agents.allSatisfy { $0.overridesDefaults == nil && $0.hasOverrides })
        let preferences = try JSONDecoder().decode(SourcePreferences.self, from: Data(#"{"automaticDiscovery":false,"disabledSources":[]}"#.utf8))
        XCTAssertNil(preferences.defaults)
        var defaults = PlatformDefaults(); defaults.voice = platform
        try store.update { $0.sourcePreferences = preferences; $0.sourcePreferences?.defaults = ["codex": defaults] }
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.snapshot.version, 3)
        XCTAssertEqual(reopened.snapshot.agents.map { reopened.resolvedProfile($0).voice }, old.agents.map(\.voice))
        XCTAssertEqual(reopened.snapshot.queue.map(\.voice), old.queue.map(\.voice))
        XCTAssertEqual(reopened.snapshot.queue.map(\.preparedText), old.queue.map(\.preparedText))
        XCTAssertEqual(reopened.snapshot.reports.map(\.text), old.reports.map(\.text))
    }

    func testInheritanceOverridesRestoreAndQueuedSnapshots() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json"), store = try InboxStore(url: url)
        store.defaultVoice = global
        var reading = ReadingSettings(); reading.summary = true
        try store.update { $0.milestoneReading = reading }
        let a = store.newProfile(id: identity("same"), name: "同名", availableVoices: [])
        let b = store.newProfile(id: identity("same", scope: "other"), name: "同名", availableVoices: [])
        try store.save(a); try store.save(b)
        XCTAssertEqual(store.resolvedProfile(a).voice, global)
        XCTAssertEqual(store.resolvedProfile(a).reading, reading)
        var defaults = PlatformDefaults(); defaults.voice = platform
        reading.language = .voice; defaults.reading = reading
        var rule = MilestoneRule(); rule.announcement = .chimeOnly; defaults.milestoneRule = rule
        try store.update { $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.defaults = ["codex": defaults, "grok-bot-cache": defaults] }
        let bot = store.newProfile(id: identity("sender", source: "grok-bot-cache"), name: "Sender", availableVoices: [])
        XCTAssertEqual(store.resolvedProfile(bot).voice, platform)
        try store.receive(Report(nativeID: "cue", agent: a.id, text: "★ 完成", occurredAt: .now), historical: false)
        let frozen = try XCTUnwrap(store.snapshot.queue.first)
        XCTAssertEqual(frozen.voice, platform); XCTAssertEqual(frozen.tier, .cue)
        XCTAssertEqual(frozen.reading?.language, .ja)
        try store.setOverrides(true, for: a.id)
        defaults.voice = global; defaults.milestoneRule?.announcement = .all
        try store.update { $0.sourcePreferences?.defaults?["codex"] = defaults }
        XCTAssertEqual(store.resolvedProfile(store.snapshot.agents[0]).voice, platform)
        XCTAssertEqual(store.resolvedProfile(store.snapshot.agents[1]).voice, global)
        try store.setOverrides(false, for: a.id)
        XCTAssertEqual(store.resolvedProfile(store.snapshot.agents[0]).voice, global)
        try store.receive(Report(nativeID: "all", agent: a.id, text: "普通完成", occurredAt: .now), historical: false)
        XCTAssertEqual(store.snapshot.queue.last?.tier, .milestone)
        XCTAssertEqual(store.snapshot.queue.last?.reading?.summary, true)
        XCTAssertEqual(store.snapshot.queue.first?.voice, frozen.voice)
        XCTAssertEqual(store.snapshot.queue.first?.tier, frozen.tier)
        // Manual replay remains an explicit request to read even under chime-only policy.
        try store.finish(frozen, state: .played)
        defaults.milestoneRule?.announcement = .chimeOnly
        try store.update { $0.sourcePreferences?.defaults?["codex"] = defaults }
        try store.enqueue(frozen.reportID)
        XCTAssertEqual(store.snapshot.queue.last?.tier, .milestone)
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.snapshot.agents[0].overridesDefaults, false)
        XCTAssertEqual(reopened.snapshot.sourcePreferences?.defaults?["grok-bot-cache"], store.snapshot.sourcePreferences?.defaults?["grok-bot-cache"])
        XCTAssertEqual(reopened.snapshot.queue.map(\.voice), store.snapshot.queue.map(\.voice))
    }

    func testNewSpeakersOnlyStaggerWithinOptedInPlatformAndIgnoreGroups() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json")); store.defaultVoice = global
        let other = VoiceProfile(voiceID: "fixture-other", language: "zh-CN")
        for n in 0..<2 {
            var profile = store.newProfile(id: identity("plain-\(n)"), name: "Same", availableVoices: [global, other])
            profile.department = "Group"; try store.save(profile)
        }
        XCTAssertEqual(store.snapshot.agents.map { store.resolvedProfile($0).voice }, [global, global])
        XCTAssertEqual(store.snapshot.agents.map(\.chime), ["bell", "bell"])
        var defaults = PlatformDefaults(); defaults.automaticallySeparateVoices = true
        try store.update { $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.defaults = ["grok-bot-cache": defaults] }
        for n in 0..<2 {
            var profile = store.newProfile(id: identity("sender-\(n)", source: "grok-bot-cache"), name: "Same", availableVoices: [global, other])
            profile.department = n == 0 ? "Group" : "Other"; try store.save(profile)
        }
        XCTAssertEqual(store.snapshot.agents.suffix(2).map { store.resolvedProfile($0).voice.voiceID }, [global.voiceID, other.voiceID])
        XCTAssertEqual(store.snapshot.agents.suffix(2).map(\.chime), ["bell", "wood"])
        XCTAssertTrue(store.snapshot.agents.allSatisfy { !$0.hasOverrides })
        try store.moveAgent(store.snapshot.agents[3].id, to: "Group")
        XCTAssertEqual(store.resolvedProfile(store.snapshot.agents[3]).voice, other)
        defaults.automaticallySeparateVoices = false
        try store.update { $0.sourcePreferences?.defaults?["grok-bot-cache"] = defaults }
        XCTAssertEqual(store.resolvedProfile(store.snapshot.agents[3]).voice, global)
    }

    func testDirectVoiceSelectionCapturesInheritedRuleAndValidatesInheritedLanguage() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json")); store.defaultVoice = global
        let a = store.newProfile(id: identity("a"), name: "Same", availableVoices: []); try store.save(a)
        var defaults = PlatformDefaults(); var reading = ReadingSettings(); reading.language = .ja
        defaults.reading = reading; var rule = MilestoneRule(); rule.announcement = .chimeOnly; defaults.milestoneRule = rule
        try store.update { $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.defaults = ["codex": defaults] }
        XCTAssertThrowsError(try store.assignVoice(.init(provider: "system", voiceID: "zh", name: "Chinese", language: "zh-CN"), to: a.id))
        XCTAssertFalse(store.snapshot.agents[0].hasOverrides)
        try store.assignVoice(.init(provider: "system", voiceID: "ja", name: "Japanese", language: "ja-JP"), to: a.id)
        XCTAssertEqual(store.snapshot.agents[0].overridesDefaults, true)
        XCTAssertEqual(store.snapshot.agents[0].milestoneRule.effectiveAnnouncement, .chimeOnly)
        XCTAssertEqual(store.snapshot.agents[0].reading?.language, .ja)
    }
}
