import XCTest
@testable import SonoriCore

@MainActor final class VoiceInheritanceTests: XCTestCase {
    private func identity(_ id: String, source: String = "codex", scope: String = "fixture") -> AgentIdentity {
        .init(source: source, accountScope: scope, stableAgentID: id)
    }
    private let global = VoiceProfile(voiceID: "fixture-system", language: "zh-CN")
    private let platform = VoiceProfile(voiceID: "fixture-platform", language: "ja-JP", provider: "openai")

    func testPersonaChoiceKeepsFollowingPlatformVoiceAfterReload() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("state.json")
        let store = try InboxStore(url: url)
        let profile = store.newProfile(id: identity("persona"), name: "Fixture", availableVoices: [])
        try store.save(profile)
        try store.adjustVoice(for: profile.id) { $0.style = "sajiao" }
        var defaults = PlatformDefaults(); defaults.voice = platform
        try store.update { $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.defaults = ["codex": defaults] }
        let reloaded = try InboxStore(url: url)
        let saved = try XCTUnwrap(reloaded.snapshot.agents.first { $0.id == profile.id })
        XCTAssertFalse(saved.overridesVoice)
        XCTAssertEqual(reloaded.resolvedProfile(saved).voice.voiceID, platform.voiceID)
        XCTAssertEqual(reloaded.resolvedProfile(saved).voice.style, "sajiao")
        try reloaded.adjustVoice(for: profile.id) { $0.style = nil }
        let restored = try XCTUnwrap(reloaded.snapshot.agents.first { $0.id == profile.id })
        XCTAssertNil(reloaded.resolvedProfile(restored).voice.style)
        XCTAssertEqual(reloaded.resolvedProfile(restored).voice.voiceID, platform.voiceID)
    }
    func testDeliveryChoiceIsItsOwnFieldAndKeepsFollowingTheVoice() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("state.json")
        let store = try InboxStore(url: url)
        var defaults = PlatformDefaults(); defaults.voice = platform
        try store.update { $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.defaults = ["codex": defaults] }
        let profile = store.newProfile(id: identity("delivery"), name: "Fixture", availableVoices: [])
        try store.save(profile)
        try store.adjustVoice(for: profile.id) { $0.delivery = "mature" }
        try store.adjustVoice(for: profile.id) { $0.delivery = DeliveryPreset.customID; $0.deliveryCue = "像老同事汇报" }
        let reloaded = try InboxStore(url: url)
        let saved = try XCTUnwrap(reloaded.snapshot.agents.first { $0.id == profile.id })
        XCTAssertFalse(saved.overridesVoice, "a delivery is not a voice choice")
        XCTAssertEqual(saved.overriddenFields, [.delivery])
        let resolved = reloaded.resolvedProfile(saved).voice
        XCTAssertEqual(resolved.voiceID, platform.voiceID)
        XCTAssertEqual(resolved.delivery, DeliveryPreset.customID); XCTAssertEqual(resolved.deliveryCue, "像老同事汇报")
        XCTAssertNil(resolved.style, "persona untouched")
        try reloaded.adjustVoice(for: profile.id) { $0.delivery = nil; $0.deliveryCue = nil }
        let restored = try XCTUnwrap(reloaded.snapshot.agents.first { $0.id == profile.id })
        XCTAssertEqual(restored.overriddenFields, [])
        XCTAssertNil(reloaded.resolvedProfile(restored).voice.delivery)
    }
    /// Before #261 a persona's `voices:` replaced the chosen voice on Chinese reads. A speaker that
    /// chose both its voice and that persona actually sounded like the persona's voice; loading
    /// once pins that voice so the upgrade changes nothing audible. Following speakers keep following.
    func testUpgradePinsThePersonaVoiceOnlyWhereItWasHeard() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("state.json")
        var snapshot = InboxSnapshot()
        var chosen = AgentProfile(id: identity("chosen"), name: "Chosen", voice: VoiceProfile(voiceID: "zh_female_vv_uranus_bigtts", language: "zh-CN", provider: "doubao", model: "seed-tts-2.0"))
        chosen.overridesDefaults = true; chosen.voice.style = "sajiao"
        chosen.catalogVoice = LineupVoice(provider: "doubao", voiceID: "zh_female_vv_uranus_bigtts", name: "VV", language: "zh-CN", model: "seed-tts-2.0")
        var following = AgentProfile(id: identity("following"), name: "Following", voice: chosen.voice)
        following.overridesDefaults = false; following.voice.style = "sajiao"
        var english = chosen; english.id = identity("english"); english.voice.language = "en-US"; english.catalogVoice = nil
        var global = chosen; global.id = identity("global"); global.voice.style = nil
        snapshot.persona = "sajiao"
        snapshot.agents = [chosen, following, english, global]
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        try JSONEncoder().encode(snapshot).write(to: url)
        let store = try InboxStore(url: url)
        let pinned = try XCTUnwrap(store.snapshot.agents.first { $0.id == chosen.id })
        XCTAssertEqual(pinned.voice.voiceID, "zh_female_sajiaoxuemei_uranus_bigtts", "what it sounded like before")
        XCTAssertEqual(pinned.catalogVoice?.voiceID, "zh_female_sajiaoxuemei_uranus_bigtts")
        XCTAssertEqual(pinned.voice.style, "sajiao"); XCTAssertNil(pinned.voice.delivery)
        XCTAssertEqual(store.snapshot.agents.first { $0.id == following.id }?.voice.voiceID, "zh_female_vv_uranus_bigtts", "a following speaker is not pinned")
        XCTAssertEqual(store.snapshot.agents.first { $0.id == english.id }?.voice.voiceID, "zh_female_vv_uranus_bigtts", "persona voices only replaced Chinese reads")
        XCTAssertEqual(store.snapshot.agents.first { $0.id == global.id }?.voice.voiceID, "zh_female_sajiaoxuemei_uranus_bigtts", "its own voice under the global persona was heard the same way")
        XCTAssertNil(store.snapshot.agents.first { $0.id == global.id }?.voice.style, "pinning the voice does not pin the persona")
        // Runs once: choosing the original voice back must survive the next launch.
        try store.assignVoice(LineupVoice(provider: "doubao", voiceID: "zh_female_vv_uranus_bigtts", name: "VV", language: "zh-CN", model: "seed-tts-2.0"), to: chosen.id)
        XCTAssertEqual(try InboxStore(url: url).snapshot.agents.first { $0.id == chosen.id }?.voice.voiceID, "zh_female_vv_uranus_bigtts")
    }
    func testOldSnapshotRetainsExplicitBindingsAndFrozenJobs() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let url = root.appendingPathComponent("state.json")
        let fixture = try XCTUnwrap(Bundle.module.url(forResource: "inbox-v2-m2", withExtension: "json", subdirectory: "Fixtures"))
        try Data(contentsOf: fixture).write(to: root.appendingPathComponent("inbox-v1.json"))
        try LegacyInboxImport.run(directory: root, state: url)
        let store = try InboxStore(url: url)
        let old = store.snapshot
        XCTAssertEqual(old.agents.count, 2)
        XCTAssertTrue(old.agents.allSatisfy { $0.overridesDefaults == nil && $0.hasOverrides })
        let preferences = try JSONDecoder().decode(SourcePreferences.self, from: Data(#"{"automaticDiscovery":false,"disabledSources":[]}"#.utf8))
        XCTAssertNil(preferences.defaults)
        var defaults = PlatformDefaults(); defaults.voice = platform
        try store.update { $0.sourcePreferences = preferences; $0.sourcePreferences?.defaults = ["codex": defaults] }
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.snapshot.version, InboxPersistence.version)
        XCTAssertEqual(reopened.snapshot.agents.map { reopened.resolvedProfile($0).voice }, old.agents.map(\.voice), "explicit legacy bindings win over the new platform default")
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
        try store.update { $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.defaults = ["codex": defaults, "deepseek-harness": defaults] }
        let bot = store.newProfile(id: identity("sender", source: "deepseek-harness"), name: "Sender", availableVoices: [])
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
        XCTAssertEqual(reopened.snapshot.sourcePreferences?.defaults?["deepseek-harness"], store.snapshot.sourcePreferences?.defaults?["deepseek-harness"])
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
        // Only the voice became its own (#238): rule and reading still come from the platform.
        XCTAssertEqual(store.snapshot.agents[0].overriddenFields, [.voice])
        XCTAssertEqual(store.resolvedProfile(store.snapshot.agents[0]).milestoneRule.effectiveAnnouncement, .chimeOnly)
        XCTAssertEqual(store.resolvedProfile(store.snapshot.agents[0]).reading?.language, .ja)
    }
}
