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
        let voiceName = LineupCatalog.voice(of: profile).name
        var parts = ["实际声音：\(provider) · \(voiceName) · \(voice.language)。"]
        let cueIsEmpty = voice.deliveryCue?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ?? true
        let chosen = voice.delivery == DeliveryPreset.customID ? (cueIsEmpty ? "自定义指令还没写，先跟随人设" : "自定义指令") : DeliveryCatalog[voice.delivery]?.name
        guard let persona = result.persona else {
            if let chosen { parts.append(deliveryLine(chosen: chosen, delivery: result.delivery)) }
            return parts.joined(separator: " ") + " 标准播报，不应用人设。"
        }
        parts.append(deliveryLine(chosen: chosen ?? "跟随人设「\(persona.name)」", delivery: result.delivery))
        if result.wording != nil { parts.append("摘要口吻随人设变化；需要已连接的摘要服务。") }
        else { parts.append("当前读原文，正文措辞不随人设改变。") }
        return parts.joined(separator: " ")
    }
    /// 「演绎：沉稳成熟，发送语气指令。」 or what the vendor can actually do with it.
    private static func deliveryLine(chosen: String, delivery: SpeechDelivery) -> String {
        var effects: [String] = []
        if delivery.persona != nil { effects.append("发送语气指令") }
        if delivery.prosody != .neutral { effects.append("调整语速／音高") }
        return "演绎：\(chosen)，" + (effects.isEmpty ? "当前服务和语言不改变声线。" : effects.joined(separator: "、") + "，音色不变。")
    }

    @MainActor static func previewProfile(_ persona: Persona, store: InboxStore) -> AgentProfile {
        var profile = AgentProfile(id: OnboardingHookStatus.previewIdentity, name: "人设示例", voice: store.defaultVoice)
        profile.overridesDefaults = true
        profile.voice.style = persona.id
        profile.reading = ReadingSettings()
        return profile
    }
}
