import SonoriCore
import SonoriAudio

enum PersonaFeedback {
    @MainActor static func describe(profile: AgentProfile, store: InboxStore, catalog: PersonaCatalog) -> String {
        let reading = profile.reading ?? store.inheritedReading(for: profile.id.source)
        var voice = profile.voice.binding(profile.catalogVoice).forReading(reading.language)
        if voice.style == nil { voice.style = store.snapshot.persona }
        let result = PersonaResolution(voice: voice, reading: reading, catalog: catalog,
                                      qwenUseIntl: store.snapshot.voiceProviderSettings?["qwen"]?.qwenUseIntl ?? false)
        let provider = LineupCatalog.providerName(voice.provider)
        let voiceName = result.delivery.voice?.voice ?? LineupCatalog.voice(of: profile).name
        var parts = ["实际声音：\(provider) · \(voiceName) · \(voice.language)。"]
        guard let persona = result.persona else { return parts[0] + " 标准播报，不应用人设。" }
        if result.delivery.voice != nil { parts.append("「\(persona.name)」使用配套音色。") }
        else { parts.append("保留当前音色。") }
        if result.delivery.persona != nil { parts.append("向声音服务发送此语言的人设声线指令。") }
        if result.delivery.prosody != .neutral { parts.append("应用人设语速／音高（以服务支持项为准）。") }
        if result.delivery.voice == nil && result.delivery.persona == nil && result.delivery.prosody == .neutral {
            parts.append("当前服务和语言不改变声线。")
        }
        if result.wording != nil { parts.append("摘要口吻随人设变化；需要已连接的摘要服务。") }
        else { parts.append("当前读原文，正文措辞不随人设改变。") }
        return parts.joined(separator: " ")
    }

    @MainActor static func previewProfile(_ persona: Persona, store: InboxStore) -> AgentProfile {
        var profile = AgentProfile(id: OnboardingHookStatus.previewIdentity, name: "人设示例", voice: store.defaultVoice)
        profile.overridesDefaults = true
        profile.voice.style = persona.id
        profile.reading = ReadingSettings()
        return profile
    }
}
