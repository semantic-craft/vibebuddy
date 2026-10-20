import XCTest
import SonoriAudio
@testable import SonoriCore

/// #264: a quick preset is a one-time form fill. It writes the fields its confirmation lists and
/// nothing else; each field edited afterwards reads 「已单独改」; the origin survives a relaunch;
/// a profile from before #264 reads 「自定组合」.
@MainActor final class QuickPresetTests: XCTestCase {
    private let personas = PersonaLibraryLoader.bundled()
    private var root: URL!
    private var url: URL { root.appendingPathComponent("state.json") }
    private let speaker = AgentIdentity.platformSpeaker("codex")

    override func setUp() {
        root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    }
    override func tearDown() { try? FileManager.default.removeItem(at: root) }

    private func makeStore() throws -> InboxStore {
        let store = try InboxStore(url: url)
        store.personas = personas
        return store
    }
    /// A Doubao speaker with its own voice, 「沉稳成熟」 delivery, a prefix and a Japanese summary rule.
    private func seed(_ store: InboxStore) throws {
        var profile = AgentProfile(id: speaker, name: "Codex", voice: VoiceProfile(voiceID: "zh_female_vv_uranus_bigtts", language: "zh-CN", provider: "doubao"))
        profile.overridesDefaults = true
        profile.catalogVoice = LineupVoice(provider: "doubao", voiceID: "zh_female_vv_uranus_bigtts", name: "Vivi", language: "zh-CN")
        profile.voice.delivery = "mature"
        profile.prefix = "小 C"
        var reading = ReadingSettings(); reading.summary = true; profile.reading = reading
        try store.save(profile)
    }
    private func profile(_ store: InboxStore) throws -> AgentProfile { try XCTUnwrap(store.snapshot.agents.first { $0.id == speaker }) }
    private func preset(_ id: String) throws -> QuickPreset { try XCTUnwrap(QuickPreset.named(id, personas: personas)) }

    func testPresetWritesOnlyTheFieldsItsConfirmationLists() throws {
        let store = try makeStore(); try seed(store)
        var style = store.contentStyle.configuration; style.style = .concise; try store.contentStyle.save(style)
        let sajiao = store.quickPresetPlan(try preset("sajiao"), for: try profile(store), voiceName: { $0.catalogVoice?.name ?? $0.voice.voiceID })
        XCTAssertEqual(sajiao.changedFields, [.persona, .voice, .delivery], "the persona card lists persona, recommended voice and 「跟随人设」; the shape is kept")
        XCTAssertEqual(sajiao.items.first { $0.field == .voice }?.after, "撒娇学妹 2.0", "the persona file's `voices:` is the recommendation")
        XCTAssertEqual(sajiao.items.first { $0.field == .shape }?.before, "简短")
        try store.applyQuickPreset(sajiao, to: speaker)
        var saved = try profile(store)
        XCTAssertEqual(saved.voice.style, "sajiao")
        XCTAssertEqual(store.resolvedProfile(saved).voice.voiceID, "zh_female_sajiaoxuemei_uranus_bigtts")
        XCTAssertNil(saved.voice.delivery, "「跟随人设」 was listed, so the old 沉稳成熟 goes")
        XCTAssertEqual(store.contentStyle.configuration.style, .concise, "not listed, not written")
        XCTAssertEqual(saved.prefix, "小 C"); XCTAssertEqual(saved.reading?.summary, true)
        XCTAssertEqual(saved.presetID, "sajiao"); XCTAssertEqual(saved.presetEdits, [])

        let action = store.quickPresetPlan(try preset(QuickPreset.actionID), for: saved, voiceName: { $0.catalogVoice?.name ?? "" })
        XCTAssertEqual(action.changedFields, [.shape], "the shape-only card touches nothing else")
        XCTAssertEqual(action.items.first { $0.field == .shape }?.note?.contains("全局"), true, "the global scope is said in the confirmation")
        try store.applyQuickPreset(action, to: speaker)
        saved = try profile(store)
        XCTAssertEqual(store.contentStyle.configuration.style, .action)
        XCTAssertEqual(saved.voice.style, "sajiao"); XCTAssertEqual(store.resolvedProfile(saved).voice.voiceID, "zh_female_sajiaoxuemei_uranus_bigtts"); XCTAssertNil(saved.voice.delivery)
        // The 撒娇少女 card still owns the title; 播报内容 reads 「来自行动优先」 beside it (the issue's 少女 + 行动优先 flow).
        let sajiaoCard = try preset("sajiao")
        XCTAssertEqual(saved.presetID, "sajiao")
        XCTAssertEqual(saved.comboTitle(preset: sajiaoCard, globalShape: .action), "撒娇少女")
        XCTAssertEqual(saved.comboSource(.shape, preset: sajiaoCard, globalShape: .action), .preset("行动优先"))
        XCTAssertEqual(saved.comboSource(.persona, preset: sajiaoCard, globalShape: .action), .preset("撒娇少女"))
        XCTAssertEqual(saved.comboSource(.shape, preset: sajiaoCard, globalShape: .detailed), .edited, "the global shape changed elsewhere")
        XCTAssertEqual(saved.comboSource(.shape, preset: sajiaoCard, globalShape: nil), .custom, "reading the original: no shape applies")
        // The other order: the persona card applied after the shape card keeps the shape origin too.
        try store.setOverrides(false, for: speaker)
        try store.followPlatformVoice(for: speaker)
        try store.applyQuickPreset(store.quickPresetPlan(try preset(QuickPreset.actionID), for: try profile(store), voiceName: { _ in "" }), to: speaker)
        try store.applyQuickPreset(store.quickPresetPlan(sajiaoCard, for: try profile(store), voiceName: { _ in "" }), to: speaker)
        saved = try profile(store)
        XCTAssertEqual(saved.presetID, "sajiao"); XCTAssertEqual(Set(saved.presetFields ?? []), [.persona, .delivery, .shape], "following the platform voice: nothing to recommend, so no voice")
        XCTAssertEqual(saved.comboSource(.shape, preset: sajiaoCard, globalShape: .action), .preset("行动优先"))
    }

    func testEditingOneFieldChangesOnlyItsBadgeAndTheTitleCount() throws {
        let store = try makeStore(); try seed(store)
        let sajiao = try preset("sajiao")
        try store.applyQuickPreset(store.quickPresetPlan(sajiao, for: try profile(store), voiceName: { _ in "" }), to: speaker)
        var saved = try profile(store)
        XCTAssertEqual(saved.comboTitle(preset: sajiao, globalShape: .concise), "撒娇少女")
        XCTAssertEqual(saved.comboSource(.persona, preset: sajiao, globalShape: .concise), .preset("撒娇少女"))
        XCTAssertEqual(saved.comboSource(.shape, preset: sajiao, globalShape: .concise), .custom, "the persona card never filled the shape in")

        try store.adjustVoice(for: speaker) { $0.delivery = "mature" }
        saved = try profile(store)
        XCTAssertEqual(saved.comboSource(.delivery, preset: sajiao, globalShape: .concise), .edited)
        XCTAssertEqual(saved.comboSource(.persona, preset: sajiao, globalShape: .concise), .preset("撒娇少女"), "the other fields keep their origin")
        XCTAssertEqual(saved.voice.style, "sajiao"); XCTAssertEqual(store.resolvedProfile(saved).voice.voiceID, "zh_female_sajiaoxuemei_uranus_bigtts")
        XCTAssertEqual(saved.comboTitle(preset: sajiao, globalShape: .concise), "撒娇少女（已改 1 项）")

        try store.assignVoice(LineupVoice(provider: "doubao", voiceID: "zh_female_vv_uranus_bigtts", name: "Vivi", language: "zh-CN"), to: speaker)
        saved = try profile(store)
        XCTAssertEqual(saved.comboSource(.voice, preset: sajiao, globalShape: .concise), .edited)
        XCTAssertEqual(saved.voice.delivery, "mature", "the voice change does not undo the delivery change")
        XCTAssertEqual(saved.comboTitle(preset: sajiao, globalShape: .concise), "撒娇少女（已改 2 项）")

        // The shape card on top keeps the persona card's title and edits; the shape reads the global
        // preference, so changing it anywhere counts as edited.
        let action = try preset(QuickPreset.actionID)
        try store.applyQuickPreset(store.quickPresetPlan(action, for: saved, voiceName: { _ in "" }), to: speaker)
        saved = try profile(store)
        XCTAssertEqual(saved.presetID, "sajiao"); XCTAssertEqual(saved.presetEdits, [.delivery, .voice])
        XCTAssertEqual(saved.comboTitle(preset: sajiao, globalShape: .action), "撒娇少女（已改 2 项）")
        XCTAssertEqual(saved.comboSource(.shape, preset: sajiao, globalShape: .action), .preset("行动优先"))
        XCTAssertEqual(saved.comboSource(.shape, preset: sajiao, globalShape: .detailed), .edited)
        XCTAssertEqual(saved.comboSource(.shape, preset: sajiao, globalShape: nil), .custom, "读原文: the shape row shows no preset origin")

        try store.setOverrides(false, for: speaker)
        XCTAssertEqual(try profile(store).comboTitle(preset: sajiao, globalShape: .action), "自定组合", "恢复默认 forgets the preset with the fields")
    }

    func testSettingsVoiceChangeUpdatesPlatformPresetFeedback() throws {
        let store = try makeStore(); try seed(store)
        let sajiao = try preset("sajiao")
        try store.applyQuickPreset(store.quickPresetPlan(sajiao, for: try profile(store), voiceName: { _ in "" }), to: speaker)
        try store.updatePlatformDefaults(for: "codex") { $0.voice?.voiceID = "changed-in-settings" }
        let saved = try profile(store)
        XCTAssertEqual(saved.comboSource(.voice, preset: sajiao, globalShape: .concise), .edited)
        XCTAssertEqual(saved.comboSource(.persona, preset: sajiao, globalShape: .concise), .preset("撒娇少女"))
        XCTAssertEqual(store.resolvedProfile(saved).voice.voiceID, "changed-in-settings")
    }

    func testPresetOriginSurvivesARelaunch() throws {
        let store = try makeStore(); try seed(store)
        let sajiao = try preset("sajiao")
        try store.applyQuickPreset(store.quickPresetPlan(sajiao, for: try profile(store), voiceName: { _ in "" }), to: speaker)
        try store.adjustVoice(for: speaker) { $0.delivery = "mature" }
        let reloaded = try makeStore()
        let saved = try XCTUnwrap(reloaded.snapshot.agents.first { $0.id == speaker })
        XCTAssertEqual(saved.presetID, "sajiao"); XCTAssertEqual(saved.presetEdits, [.delivery])
        XCTAssertEqual(saved.comboTitle(preset: sajiao, globalShape: .concise), "撒娇少女（已改 1 项）")
        XCTAssertEqual(reloaded.resolvedProfile(saved).voice.delivery, "mature")
    }

    func testProfileFromBeforePresetsReadsAsACustomCombination() throws {
        let json = """
        {"id":{"source":"codex","accountScope":"fixture","stableAgentID":"codex"},"name":"Codex",
         "voice":{"voiceID":"zh_female_vv_uranus_bigtts","language":"zh-CN","rate":0.5,"volume":1,"provider":"doubao","style":"sajiao"},
         "overridesDefaults":true}
        """
        let profile = try JSONDecoder().decode(AgentProfile.self, from: Data(json.utf8))
        XCTAssertNil(profile.presetID); XCTAssertNil(profile.presetEdits)
        let sajiao = try preset("sajiao")
        XCTAssertEqual(profile.comboTitle(preset: sajiao, globalShape: .concise), "自定组合", "the persona matches a card, but nobody applied it")
        for field in ComboField.allCases { XCTAssertEqual(profile.comboSource(field, preset: sajiao, globalShape: .concise), .custom) }
    }

    /// A new user's speaker follows its platform (`overridesDefaults == false`): the card fixes only what it lists.
    func testFreshFollowingSpeakerKeepsFollowingWhatTheCardDoesNotFill() throws {
        let store = try makeStore()
        var defaults = PlatformDefaults(); defaults.voice = VoiceProfile(voiceID: "Aoede", language: "zh-CN", provider: "gemini")
        try store.update { $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.defaults = ["codex": defaults] }
        try store.save(store.newProfile(id: speaker, name: "Codex", availableVoices: []))
        let sajiao = try preset("sajiao")
        try store.applyQuickPreset(store.quickPresetPlan(sajiao, for: try profile(store), voiceName: { _ in "Aoede" }), to: speaker)
        let saved = try profile(store)
        XCTAssertFalse(saved.overridesVoice, "no recommended Gemini voice: the voice keeps following the platform")
        XCTAssertEqual(saved.voice.style, "sajiao"); XCTAssertEqual(saved.presetID, "sajiao")
        XCTAssertEqual(store.resolvedProfile(saved).voice.voiceID, "Aoede")
        XCTAssertEqual(saved.comboSource(.voice, preset: sajiao, globalShape: .concise), .custom)
    }

    func testAFieldThePresetKeptIsNotBadgedAsItsOwn() throws {
        let store = try makeStore()
        // No bundled persona file lists a Gemini voice (Sources/SonoriCore/Personas/*.md): the card fills persona and delivery only.
        var gemini = AgentProfile(id: speaker, name: "Codex", voice: VoiceProfile(voiceID: "Aoede", language: "zh-CN", provider: "gemini"))
        gemini.overridesDefaults = true; gemini.voice.delivery = "soft"
        try store.save(gemini)
        let sajiao = try preset("sajiao")
        let plan = store.quickPresetPlan(sajiao, for: try profile(store), voiceName: { _ in "Aoede" })
        XCTAssertEqual(plan.changedFields, [.persona, .delivery])
        XCTAssertEqual(plan.items.first { $0.field == .voice }?.note?.contains("Gemini"), true)
        try store.applyQuickPreset(plan, to: speaker)
        let saved = try profile(store)
        XCTAssertEqual(saved.comboSource(.voice, preset: sajiao, globalShape: .concise), .custom, "kept, so not 「来自撒娇少女」")
        XCTAssertEqual(saved.comboSource(.delivery, preset: sajiao, globalShape: .concise), .preset("撒娇少女"))
        XCTAssertEqual(saved.comboTitle(preset: sajiao, globalShape: .concise), "撒娇少女")
    }
}
