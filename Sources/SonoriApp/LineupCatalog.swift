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
        "平台：\(PlatformInfo.info(for: identity.source).name)\n账号／工作区：\(identity.accountScope)\n身份：\(identity.stableAgentID)"
    }

    // Cursor's existing scope carries the workspace. Other adapters do not persist a project.
    static func workspace(of identity: AgentIdentity) -> String? {
        if identity.source == "grok-build", let range = identity.accountScope.range(of: ":grok-build:") {
            // Grok Build names workspaces by the percent-encoded cwd; show its last component.
            let raw = String(identity.accountScope[range.upperBound...])
            return clean(URL(fileURLWithPath: raw.removingPercentEncoding ?? raw).lastPathComponent)
        }
        guard identity.source == "cursor", let range = identity.accountScope.range(of: ":cursor:") else { return nil }
        return clean(String(identity.accountScope[range.upperBound...]))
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
        names(base: base, peers: peers)[profile.id] ?? base
    }
    /// A snapshot refresh resolves a whole title group at once. Account ranks and
    /// suffix collisions are shared by that group, rather than rebuilt per row.
    static func displayNames(agents: [AgentProfile], bases: [AgentIdentity: String]) -> [AgentIdentity: String] {
        let groups = Dictionary(grouping: agents) { bases[$0.id] ?? baseName(of: $0, reports: []) }
        var result: [AgentIdentity: String] = [:]
        for (base, peers) in groups { result.merge(names(base: base, peers: peers)) { first, _ in first } }
        return result
    }
    private static func names(base: String, peers: [AgentProfile]) -> [AgentIdentity: String] {
        guard peers.count > 1 else { return Dictionary(peers.map { ($0.id, base) }, uniquingKeysWith: { first, _ in first }) }
        let scopes = Set(peers.map(\.id.accountScope)).sorted()
        let ranks = Dictionary(uniqueKeysWithValues: scopes.enumerated().map { ($0.element, $0.offset + 1) })
        let labels = Dictionary(peers.map { profile in
            (profile.id, workspace(of: profile.id) ?? "账号\(ranks[profile.id.accountScope] ?? 1)")
        }, uniquingKeysWith: { first, _ in first })
        let labelCounts = labels.values.reduce(into: [String: Int]()) { $0[$1, default: 0] += 1 }
        let ids = peers.map(\.id.stableAgentID)
        var suffixCounts: [Int: [Substring: Int]] = [:]
        var result: [AgentIdentity: String] = [:]
        for profile in peers {
            let scope = labels[profile.id]!
            let qualified = "\(base) · \(scope)"
            guard labelCounts[scope, default: 0] > 1 else { result[profile.id] = qualified; continue }
            var length = 6
            while length < profile.id.stableAgentID.count {
                if suffixCounts[length] == nil {
                    suffixCounts[length] = ids.reduce(into: [:]) { $0[$1.suffix(length), default: 0] += 1 }
                }
                if suffixCounts[length]?[profile.id.stableAgentID.suffix(length), default: 0] ?? 0 <= 1 { break }
                length += 1
            }
            result[profile.id] = "\(qualified) · \(PlatformInfo.info(for: profile.id.source).name) #\(profile.id.stableAgentID.suffix(length))"
        }
        return result
    }

    static func baseName(of profile: AgentProfile, reports: [Report], sourceName: String? = nil) -> String {
        let identity = profile.id
        let platform = PlatformInfo.info(for: identity.source)
        // Existing attachment/discovery placeholders are not source-provided display names.
        let legacyName = identity.source == "antigravity" ? "Antigravity" : identity.source == "yobiru" ? "Yobiru（可选）" : platform.name
        let prefixes = [platform.name, legacyName]
        let placeholders = prefixes.flatMap { ["\($0) · \(identity.stableAgentID)", "\($0) · \(identity.stableAgentID.suffix(6))"] }
        if platform.speakerKind == .session {
            if let name = SessionTitle.userMessage(profile.name), !placeholders.contains(name),
               name != identity.stableAgentID, !name.hasSuffix(" · 会话") { return name }
            if profile.retainsSession == true, let name = SessionTitle.userMessage(profile.name), !placeholders.contains(name) { return name }
            if let sourceName = SessionTitle.userMessage(sourceName) { return SessionTitle.displayName(title: sourceName) }
            let title = reports.filter { $0.agent == identity }.sorted { $0.occurredAt < $1.occurredAt }
                .lazy.compactMap { SessionTitle.userMessage($0.requirementContext) }.first
            if title == nil, let name = SessionTitle.userMessage(profile.name), name.hasSuffix(" · 会话") { return name }
            let name = SessionTitle.displayName(title: title, project: workspace(of: identity))
            return title == nil ? name : [workspace(of: identity), name].compactMap { $0 }.joined(separator: " · ")
        }
        if let name = clean(profile.name), (platform.speakerKind == .bot || name != identity.stableAgentID), !placeholders.contains(name) { return name }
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
    static func groups(query: String, filter: VoiceFilter, favorites: [String], entries: [Entry]) -> [(String, [Entry])] {
        let requestedLanguage = filter.language
        let language = requestedLanguage?.rawValue ?? ""
        let matched = entries.filter { entry in
            let languageMatches = filter == .all || (filter == .favorites ? favorites.contains(entry.id) :
                entry.binding.provider == "system" ? entry.binding.language.hasPrefix(language) : requestedLanguage.map { entry.catalog.speaks($0) } ?? false)
            return languageMatches && !VoiceCatalog.search(query, in: [entry.catalog]).isEmpty
        }.map { entry in
            guard let requestedLanguage, entry.binding.provider != "system" else { return entry }
            return Entry(binding: LineupVoice(provider: entry.binding.provider, voiceID: entry.binding.voiceID, name: entry.binding.name, language: requestedLanguage.bcp47, model: entry.binding.model), catalog: entry.catalog)
        }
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
    struct Presentation {
        let available: [(String, [Entry])]
        let locked: [(String, [Entry])]
    }
    static func presentation(query: String, filter: VoiceFilter, favorites: [String], configured: Set<String>, entries: [Entry]) -> Presentation {
        let groups = groups(query: query, filter: filter, favorites: favorites, entries: entries)
        let available = groups.compactMap { name, rows -> (String, [Entry])? in
            let selectable = rows.filter { $0.selectable || configured.contains($0.binding.provider) }
            return selectable.isEmpty ? nil : (name, selectable)
        }
        let lockedRows = groups.flatMap(\.1).filter { !$0.selectable && !configured.contains($0.binding.provider) }
        let providers = Array(Set(lockedRows.map { $0.binding.provider })).sorted()
        return Presentation(available: available, locked: providers.map { provider in (provider, lockedRows.filter { $0.binding.provider == provider }) })
    }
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
