import Foundation

/// Display metadata for the selected voice; VoiceProfile carries playback routing.
public struct LineupVoice: Codable, Hashable, Sendable, Identifiable {
    public let provider: String
    public let voiceID: String
    public let name: String
    public let language: String
    public let model: String?
    public var id: String { [provider, model ?? "", voiceID].map { "\($0.utf8.count):\($0)" }.joined() }
    public init(provider: String, voiceID: String, name: String, language: String, model: String? = nil) {
        self.provider = provider; self.voiceID = voiceID; self.name = name; self.language = language; self.model = model
    }
}

public enum AnnouncementRule: String, Codable, CaseIterable, Sendable {
    case chimeOnly, milestones, all
    public var label: String {
        switch self { case .chimeOnly: "只响提示音"; case .milestones: "里程碑朗读"; case .all: "全部朗读" }
    }
}

public struct MilestoneRule: Codable, Equatable, Sendable {
    public var announcement: AnnouncementRule?
    public var effectiveAnnouncement: AnnouncementRule { announcement ?? (alwaysRead ? .all : .milestones) }
    public var alwaysRead = false
    public var keywords: [String] = []
    public init() {}
}

public enum LineupFailure: Error, LocalizedError {
    case insufficientVoices, missingAgent, invalidDepartment, unavailableVoice
    case languageConflict([AgentIdentity])
    public var errorDescription: String? {
        switch self {
        case .insufficientVoices: "预设包的不同音色不足以覆盖本分组；没有修改任何绑定。"
        case .missingAgent: "说话者已不存在，请重新选择。"
        case .invalidDepartment: "请输入分组名称。"
        case .unavailableVoice: "系统音色已不可用，请刷新后重新选择；原绑定未修改。"
        case .languageConflict(let identities): "音色与现有朗读语言冲突（\(identities.count) 位）；请先调整朗读语言，原绑定未修改。"
        }
    }
}

extension AgentIdentity {
    private static let tokenCache = BoundedCache<AgentIdentity, String>(capacity: 2048)
    /// Row identifiers use this on every lineup render; JSON-encoding it each time dominated
    /// rendering hundreds of rows, so the stable result is memoised.
    public var dragToken: String {
        let key = self
        if let cached = Self.tokenCache.value(for: key) { return cached }
        let encoder = JSONEncoder()
        encoder.outputFormatting = .sortedKeys
        let token = (try? encoder.encode(self).base64EncodedString()) ?? ""
        Self.tokenCache.insert(token, for: key)
        return token
    }
    public static func fromDragToken(_ token: String) -> Self? {
        guard let data = Data(base64Encoded: token) else { return nil }
        return try? JSONDecoder().decode(Self.self, from: data)
    }
}

@MainActor extension InboxStore {
    /// Explicit user-created groups; source roster departments remain metadata.
    public var lineupGroups: [String] {
        Array(Set(snapshot.lineupDepartments ?? [])).filter { !$0.isEmpty && $0 != "未分组" }.sorted()
    }
    public var departments: [String] {
        Array(Set(["未分组"] + (snapshot.lineupDepartments ?? []) + snapshot.agents.map(\.department))).sorted()
    }
    public func createDepartment(_ name: String) throws {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { throw LineupFailure.invalidDepartment }
        try update { state in
            if !(state.lineupDepartments ?? []).contains(name) { state.lineupDepartments = (state.lineupDepartments ?? []) + [name] }
        }
    }
    public func editAgent(_ identity: AgentIdentity, name: String, avatar: String, department: String) throws {
        let department = department.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !department.isEmpty else { throw LineupFailure.invalidDepartment }
        try update { state in
            guard let index = state.agents.firstIndex(where: { $0.id == identity }) else { throw LineupFailure.missingAgent }
            state.agents[index].name = name
            state.agents[index].avatar = avatar
            state.agents[index].department = department
        }
    }
    public func moveAgent(_ identity: AgentIdentity, to department: String) throws {
        try moveAgents([identity], to: department)
    }
    public func moveAgents(_ identities: [AgentIdentity], to department: String) throws {
        guard departments.contains(department) else { throw LineupFailure.invalidDepartment }
        try update { state in
            let indices = try identities.map { identity in
                guard let index = state.agents.firstIndex(where: { $0.id == identity }) else { throw LineupFailure.missingAgent }
                return index
            }
            for index in indices { state.agents[index].department = department }
        }
    }
    public func assignVoice(_ voice: LineupVoice, to identity: AgentIdentity) throws {
        // A merged session's voice lives on its platform speaker.
        let speaker = speaker(of: identity)
        let identity = snapshot.agents.contains(where: { $0.id == speaker }) ? speaker : identity
        try update { state in
            guard let index = state.agents.firstIndex(where: { $0.id == identity }) else { throw LineupFailure.missingAgent }
            guard (resolvedProfile(state.agents[index]).reading ?? ReadingSettings()).language.accepts(voice.language, provider: voice.provider) else { throw LineupFailure.languageConflict([identity]) }
            let current = resolvedProfile(state.agents[index]).voice
            state.agents[index].voice = current
            if voice.voiceID != current.voiceID || voice.provider != current.provider { markComboEdit(.voice, in: &state.agents[index]) }
            Self.assign(voice, to: &state.agents[index])
        }
    }
    public func toggleFavorite(_ voice: LineupVoice) throws {
        try update { state in
            var favorites = state.favoriteVoices ?? []
            if favorites.contains(voice.id) { favorites.removeAll { $0 == voice.id } }
            else { favorites.append(voice.id) }
            state.favoriteVoices = favorites
        }
    }
    public func applyPreset(_ voices: [LineupVoice], to department: String) throws {
        let members = snapshot.agents.indices.filter { snapshot.agents[$0].department == department }
        var seen = Set<String>()
        let unique = voices.filter { seen.insert([$0.provider, $0.voiceID].map { "\($0.utf8.count):\($0)" }.joined()).inserted }
        guard !members.isEmpty, unique.count >= members.count else { throw LineupFailure.insufficientVoices }
        let conflicts = zip(members, unique).compactMap { index, voice in
            (resolvedProfile(snapshot.agents[index]).reading ?? ReadingSettings()).language.accepts(voice.language, provider: voice.provider) ? nil : snapshot.agents[index].id
        }
        guard conflicts.isEmpty else { throw LineupFailure.languageConflict(conflicts) }
        // One atomic write; no wrapping, no partial application. Existing jobs stay frozen.
        try update { state in
            for (index, voice) in zip(members, unique) {
                state.agents[index] = resolvedProfile(state.agents[index])
                if voice.voiceID != state.agents[index].voice.voiceID || voice.provider != state.agents[index].voice.provider { markComboEdit(.voice, in: &state.agents[index]) }
                Self.assign(voice, to: &state.agents[index])
            }
        }
    }
    static func assign(_ voice: LineupVoice, to profile: inout AgentProfile) {
        profile.overridesDefaults = true
        profile.voice = profile.voice.binding(voice)
        if voice.provider == "system" {
            profile.voice.voiceID = voice.voiceID; profile.voice.language = voice.language
            profile.catalogVoice = nil
        } else { profile.catalogVoice = voice }
    }
}
