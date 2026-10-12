import AVFoundation
import SonoriAudio
import SonoriCore

@MainActor enum LineupCatalog {
    struct Entry: Identifiable {
        let binding: LineupVoice
        let catalog: CatalogVoice
        var id: String { binding.id }
        var selectable: Bool { binding.provider == "system" || binding.provider == VoiceProvider.edgeTTS.rawValue }
        var previewable: Bool { binding.provider == "system" }
        var providerLabel: String {
            binding.provider == "system" ? "系统 · 免 Key" : (VoiceProvider(rawValue: binding.provider)?.display ?? binding.provider) + (selectable ? " · 免 Key · 播放待 M3" : " · 待配置")
        }
    }
    static var entries: [Entry] {
        makeEntries(systemVoices: PlaybackController.voices.map {
            LineupVoice(provider: "system", voiceID: $0.identifier, name: $0.name, language: $0.language)
        })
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
    static func ensureAvailable(_ voices: [LineupVoice], installedIDs: Set<String> = Set(PlaybackController.voices.map(\.identifier))) throws {
        guard voices.filter({ $0.provider == "system" }).allSatisfy({ installedIDs.contains($0.voiceID) }) else { throw LineupFailure.unavailableVoice }
    }
    static func groups(query: String, language: String, favorites: [String], entries: [Entry] = Self.entries) -> [(String, [Entry])] {
        let requestedLanguage = VoiceLanguage(rawValue: language)
        let matched = entries.filter { entry in
            let languageMatches = language == "全部" || (language == "★ 收藏" ? favorites.contains(entry.id) :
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
                return VoiceCatalog.grouped(providerRows.map(\.catalog)).map { group in
                    ("\(languageLabel(language)) · \(provider) · \(group.category)", providerRows.filter { $0.catalog.category == group.category })
                }
            }
        }
    }
    static func languageLabel(_ language: String) -> String {
        switch String(language.prefix(2)) { case "zh": "中文"; case "ja": "日语"; case "en": "英语"; case "ko": "韩语"; default: language }
    }
    static func voice(of profile: AgentProfile) -> LineupVoice {
        profile.catalogVoice ?? LineupVoice(provider: "system", voiceID: profile.voice.voiceID, name: PlaybackController.voices.first { $0.identifier == profile.voice.voiceID }?.name ?? profile.voice.voiceID, language: profile.voice.language)
    }
    static var presets: [(String, [LineupVoice])] {
        let femaleJapanese = Set(PlaybackController.voices.filter { $0.language.hasPrefix("ja") && $0.gender == .female }.map(\.identifier))
        return [
            ("中文系统组", entries.filter { $0.previewable && $0.binding.language.hasPrefix("zh") }.map(\.binding)),
            ("日语女声组（系统）", entries.filter { $0.previewable && femaleJapanese.contains($0.binding.voiceID) }.map(\.binding)),
            ("英文系统组", entries.filter { $0.previewable && $0.binding.language.hasPrefix("en") }.map(\.binding)),
            ("免 Key 目录基础包（播放待 M3）", entries.filter { $0.binding.provider == "edgeTTS" }.map(\.binding))
        ]
    }
}
