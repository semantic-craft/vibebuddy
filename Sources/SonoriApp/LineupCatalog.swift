import AVFoundation
import SonoriAudio
import SonoriCore

enum VoiceFilter: String, CaseIterable {
    case all, chinese, japanese, korean, english, favorites
    var language: VoiceLanguage? {
        switch self { case .chinese: .chinese; case .japanese: .japanese; case .korean: .korean; case .english: .english; default: nil }
    }
    var title: String {
        switch self { case .all: "全部"; case .chinese: "中文"; case .japanese: "日语"; case .korean: "韩语"; case .english: "英语"; case .favorites: "★ 收藏" }
    }
}

@MainActor enum LineupCatalog {
    static func identityTooltip(_ identity: AgentIdentity) -> String {
        "平台：\(Platform.display(identity.source).name)\n账号／工作区：\(identity.accountScope)\n身份：\(identity.stableAgentID)"
    }

    static func displayName(of profile: AgentProfile, agents: [AgentProfile], reports: [Report], sourceNames: [AgentIdentity: String] = [:]) -> String {
        displayName(of: profile, agents: agents, bases: baseNames(agents: agents, reports: reports, sourceNames: sourceNames))
    }
    /// One pass over reports for every speaker; callers cache this per snapshot.
    static func baseNames(agents: [AgentProfile], reports: [Report], sourceNames: [AgentIdentity: String] = [:]) -> [AgentIdentity: String] {
        let byAgent = Dictionary(grouping: reports, by: \.agent)
        var result: [AgentIdentity: String] = [:]
        for agent in agents where result[agent.id] == nil {
            result[agent.id] = baseName(of: agent, reports: byAgent[agent.id] ?? [], sourceName: sourceNames[agent.id])
        }
        return result
    }
    static func displayName(of profile: AgentProfile, agents: [AgentProfile], bases: [AgentIdentity: String]) -> String {
        let base = bases[profile.id] ?? baseName(of: profile, reports: [])
        return displayName(of: profile, base: base, peers: agents.filter { bases[$0.id] == base })
    }
    /// `peers` are all speakers sharing `base` (callers group once instead of filtering per row).
    static func displayName(of profile: AgentProfile, base: String, peers: [AgentProfile]) -> String {
        guard peers.contains(where: { $0.id != profile.id }) else { return base }
        func scopeLabel(_ identity: AgentIdentity) -> String {
            let scopes = Set(peers.map(\.id.accountScope)).sorted()
            return "账号\((scopes.firstIndex(of: identity.accountScope) ?? 0) + 1)"
        }
        let scope = scopeLabel(profile.id)
        let qualified = "\(base) · \(scope)"
        guard peers.contains(where: { $0.id != profile.id && scopeLabel($0.id) == scope }) else { return qualified }
        // One account can hold several identically titled sessions.
        let ids = peers.map(\.id.stableAgentID)
        var length = 6
        while length < profile.id.stableAgentID.count && ids.filter({ $0.suffix(length) == profile.id.stableAgentID.suffix(length) }).count > 1 { length += 1 }
        return "\(qualified) · \(Platform.display(profile.id.source).name) #\(profile.id.stableAgentID.suffix(length))"
    }

    static func baseName(of profile: AgentProfile, reports: [Report], sourceName: String? = nil) -> String {
        let identity = profile.id
        let platform = Platform.display(identity.source)
        // Intake placeholders are not source-provided display names.
        let placeholders = ["\(platform.name) · \(identity.stableAgentID)", "\(platform.name) · \(identity.stableAgentID.suffix(6))"]
        // A project speaker's name is the platform and project it was created with (#176).
        if identity.isProjectSpeaker, let name = clean(profile.name) { return name }
        if platform.isShortLived {
            if let name = SessionTitle.userMessage(profile.name), !placeholders.contains(name),
               name != identity.stableAgentID, !name.hasSuffix(" · 会话") { return name }
            if profile.retainsSession == true, let name = SessionTitle.userMessage(profile.name), !placeholders.contains(name) { return name }
            if let sourceName = SessionTitle.userMessage(sourceName) { return SessionTitle.displayName(title: sourceName) }
            let title = reports.filter { $0.agent == identity }.sorted { $0.occurredAt < $1.occurredAt }
                .lazy.compactMap { SessionTitle.userMessage($0.requirementContext) }.first
            if title == nil, let name = SessionTitle.userMessage(profile.name), name.hasSuffix(" · 会话") { return name }
            return SessionTitle.displayName(title: title)
        }
        if let name = clean(profile.name), (!platform.isShortLived || name != identity.stableAgentID), !placeholders.contains(name) { return name }
        return "#\(identity.stableAgentID.suffix(6))"
    }

    private static func clean(_ value: String?) -> String? {
        let result = value?.split(whereSeparator: { $0.isWhitespace }).joined(separator: " ") ?? ""
        return result.isEmpty ? nil : result
    }

    struct Entry: Identifiable {
        let binding: LineupVoice
        let catalog: CatalogVoice
        var id: String { binding.id }
        var selectable: Bool { binding.provider == "system" || binding.provider == VoiceProvider.edgeTTS.rawValue }
        var previewable: Bool { binding.provider == "system" }
    }

    static func makeEntries(systemVoices: [LineupVoice]) -> [Entry] {
        let system = systemVoices.filter { voice in VoiceLanguage.allCases.contains { voice.language.hasPrefix($0.rawValue) } }.map { voice in
            Entry(binding: voice, catalog: CatalogVoice(voice.voiceID, voice.name, language: VoiceLanguage.allCases.first { voice.language.hasPrefix($0.rawValue) }, category: "系统 · \(voice.language)"))
        }
        return system + providerEntries
    }
    private static let providerEntries: [Entry] = VoiceProvider.readAloudProviders.flatMap { provider in
        VoiceCatalog.voices(.readAloud, provider).map { voice in
            Entry(binding: LineupVoice(provider: provider.rawValue, voiceID: voice.id, name: voice.name, language: voice.language?.bcp47 ?? "zh-CN", model: voice.requiredModel), catalog: voice)
        }
    }
    /// System voices speak their own locale; catalog voices speak every language they list.
    static func speaks(_ entry: Entry, _ language: VoiceLanguage) -> Bool {
        entry.binding.provider == "system" ? entry.binding.language.hasPrefix(language.rawValue) : entry.catalog.speaks(language)
    }
    /// Multilingual catalog voices carry a placeholder language until a language is picked.
    static func bound(_ entry: Entry, to language: VoiceLanguage) -> Entry {
        guard entry.binding.provider != "system" else { return entry }
        return Entry(binding: LineupVoice(provider: entry.binding.provider, voiceID: entry.binding.voiceID, name: entry.binding.name, language: language.bcp47, model: entry.binding.model), catalog: entry.catalog)
    }
    /// Providers in catalog order (system, then read-aloud providers).
    static func providers(in entries: [Entry]) -> [String] {
        var seen = Set<String>()
        return entries.map(\.binding.provider).filter { seen.insert($0).inserted }
    }
    static func languages(of provider: String, in entries: [Entry]) -> [VoiceLanguage] {
        let rows = entries.filter { $0.binding.provider == provider }
        return VoiceLanguage.allCases.filter { language in rows.contains { speaks($0, language) } }
    }
    /// The voices a provider offers in one language, bound to that language.
    static func voices(of provider: String, language: VoiceLanguage, in entries: [Entry]) -> [Entry] {
        entries.filter { $0.binding.provider == provider && speaks($0, language) }.map { bound($0, to: language) }
    }
    static func groups(query: String, filter: VoiceFilter, favorites: [String], entries: [Entry]) -> [(String, [Entry])] {
        let requestedLanguage = filter.language
        let matched = entries.filter { entry in
            let languageMatches = filter == .all || (filter == .favorites ? favorites.contains(entry.id) : requestedLanguage.map { speaks(entry, $0) } ?? false)
            return languageMatches && !VoiceCatalog.search(query, in: [entry.catalog]).isEmpty
        }.map { entry in requestedLanguage.map { bound(entry, to: $0) } ?? entry }
        // Use vendor grouping within each language; qualified keys prevent cross-provider collisions.
        let languages = Array(Set(matched.map { String($0.binding.language.prefix(2)) })).sorted()
        return languages.flatMap { language in
            let rows = matched.filter { $0.binding.language.hasPrefix(language) }
            let providers = Array(Set(rows.map { $0.binding.provider })).sorted()
            return providers.flatMap { provider in
                let providerRows = rows.filter { $0.binding.provider == provider }
                return [("\(languageLabel(language)) · \(providerName(provider))", providerRows)]
            }
        }
    }
    nonisolated static func providerName(_ provider: String) -> String {
        switch provider {
        case "system": "系统声音"
        case "doubao": "豆包"
        case "qwen": "千问"
        case "edgeTTS": "微软 Edge"
        default: VoiceProvider(rawValue: provider)?.display ?? "其他声音服务"
        }
    }
    struct ProviderTile: Equatable {
        let provider: String
        /// Voices in the language; 0 tiles stay visible but disabled.
        let count: Int
    }
    /// One tile per provider, plus a leading favorites tile when favorites are offered and speak the language.
    static func providerTiles(language: VoiceLanguage, favorites: [String]?, in entries: [Entry]) -> [ProviderTile] {
        let providers = providers(in: entries).map { provider in
            ProviderTile(provider: provider, count: entries.filter { $0.binding.provider == provider && speaks($0, language) }.count)
        }
        let favoriteCount = entries.filter { (favorites ?? []).contains($0.id) && speaks($0, language) }.count
        return (favoriteCount > 0 ? [ProviderTile(provider: VoicePicker.favoritesTile, count: favoriteCount)] : []) + providers
    }
    static func languageLabel(_ language: VoiceLanguage) -> String { languageLabel(language.rawValue) }
    static func languageLabel(_ language: String) -> String {
        switch String(language.prefix(2)) { case "zh": "中文"; case "ja": "日语"; case "en": "英语"; case "ko": "韩语"; default: language }
    }
    static func voice(of profile: AgentProfile) -> LineupVoice {
        profile.catalogVoice ?? LineupVoice(provider: profile.voice.provider, voiceID: profile.voice.voiceID, name: voiceName(profile.voice), language: profile.voice.language)
    }
    static func voiceName(_ voice: VoiceProfile) -> String {
        if voice.provider == "system" {
            // Direct lookup: listing and sorting every system voice per row stalled large lineups.
            return AVSpeechSynthesisVoice(identifier: voice.voiceID)?.name ?? "系统声音（暂不可用）"
        }
        return providerEntries.first { $0.binding.provider == voice.provider && $0.binding.voiceID == voice.voiceID }?.binding.name ?? "已选音色"
    }
}

/// Wording for where a speaker's settings come from (#244, #238).
enum InheritanceCopy {
    /// The voice chip on a lineup row: 「Ara」, 「跟随 Codex · Ara」, 「跟随平台默认 · Ara」. A platform
    /// speaker is the platform default, so its chip reads 「平台默认 · Ara」 (#319).
    static func voiceChip(source: VoiceSource, voice: String, speakerName: (AgentIdentity) -> String, isPlatformSpeaker: Bool = false) -> String {
        switch source {
        case .own: voice
        case .speaker(let id): "跟随 \(speakerName(id)) · \(voice)"
        case .platformDefault: isPlatformSpeaker ? "平台默认 · \(voice)" : "跟随平台默认 · \(voice)"
        }
    }
    /// The row's accessibility value fragment: 「音色 Ara」 or 「跟随…」.
    static func voiceValue(source: VoiceSource, voice: String, speakerName: (AgentIdentity) -> String, isPlatformSpeaker: Bool = false) -> String {
        source == .own ? "音色 \(voice)" : voiceChip(source: source, voice: voice, speakerName: speakerName, isPlatformSpeaker: isPlatformSpeaker)
    }
    /// The drawer's 「设置」 line: 「跟随 Codex 默认」 or 「单独设置：音色、朗读方式」.
    static func settingSummary(fields: [OverriddenField], platformName: String) -> String {
        fields.isEmpty ? "跟随 \(platformName) 默认" : "单独设置：" + fields.map(\.label).joined(separator: "、")
    }
    /// The drawer's 「当前音色」 line: the name plus its source unless chosen here.
    static func currentVoice(source: VoiceSource, voice: String, speakerName: (AgentIdentity) -> String, isPlatformSpeaker: Bool = false) -> String {
        switch source {
        case .own: voice
        case .speaker(let id): "\(voice)（跟随 \(speakerName(id))）"
        case .platformDefault: isPlatformSpeaker ? "\(voice)（平台默认）" : "\(voice)（跟随平台默认）"
        }
    }
}
