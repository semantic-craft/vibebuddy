import Foundation

/// One fixed speaker per platform, except Grok Bot, whose bots (roles) are separate speakers.
/// Sources in `projectSpeakerSources` add one speaker per platform × project (#176).
/// Session-level profiles stay stored untouched; they are shown under their speaker
/// and take voice, style, rule and reading from it.
extension AgentIdentity {
    public static let platformSpeakerScope = "platform"
    public static let projectSpeakerScope = "project"
    /// Sources whose every agent is its own speaker.
    public static let perAgentSpeakerSources: Set<String> = ["grok-bot-cache"]
    /// Sources whose sessions are voiced by the speaker of their project.
    public static let projectSpeakerSources: Set<String> = ["codex", "claude-code"]
    public static func platformSpeaker(_ source: String) -> AgentIdentity {
        AgentIdentity(source: source, accountScope: platformSpeakerScope, stableAgentID: source)
    }
    public static func projectSpeaker(_ source: String, project: String) -> AgentIdentity {
        AgentIdentity(source: source, accountScope: projectSpeakerScope, stableAgentID: project)
    }
    public var isPlatformSpeaker: Bool { accountScope == Self.platformSpeakerScope && stableAgentID == source }
    public var isProjectSpeaker: Bool { accountScope == Self.projectSpeakerScope }
    /// True for a session/agent that is merged into a platform or project speaker.
    public var usesPlatformSpeaker: Bool { !Self.perAgentSpeakerSources.contains(source) && !isPlatformSpeaker && !isProjectSpeaker }
    /// The platform speaker that voices this identity when it has no project speaker.
    /// Use `InboxStore.speaker(of:)` for the speaker that actually voices a session.
    public var speaker: AgentIdentity { usesPlatformSpeaker ? .platformSpeaker(source) : self }
}

public enum PlatformSpeakerNames {
    public static func name(_ source: String) -> String {
        switch source {
        case "zcode": "ZCode"
        case "deepseek-harness": "DeepSeek Harness"
        case "opencode": "OpenCode"
        case "claude-code": "Claude Code"
        case "codex": "Codex"
        case "cursor": "Cursor"
        case "grok-build": "Grok Build"
        case "grok-bot-cache": "Grok Bot"
        case "antigravity": "Antigravity CLI"
        case "yobiru": "Yobiru"
        default: source
        }
    }
}

@MainActor extension InboxStore {
    /// Creates the missing platform speaker for every merged source. Never removes or edits
    /// session profiles. A new speaker follows the platform defaults until it is edited.
    public func ensurePlatformSpeakers() throws {
        let missing = Set(snapshot.agents.filter(\.id.usesPlatformSpeaker).map(\.id.source))
            .filter { source in !snapshot.agents.contains { $0.id == .platformSpeaker(source) } }
        guard !missing.isEmpty else { return }
        try update { state in
            for source in missing.sorted() { state.agents.append(Self.platformSpeakerProfile(source, voice: defaultVoice)) }
        }
    }
    static func platformSpeakerProfile(_ source: String, voice: VoiceProfile) -> AgentProfile {
        var profile = AgentProfile(id: .platformSpeaker(source), name: PlatformSpeakerNames.name(source), voice: voice)
        profile.overridesDefaults = false
        profile.retainsSession = true
        return profile
    }
        /// True once the one-speaker-per-platform migration has run on this store.
    public var usesPlatformSpeakers: Bool { snapshot.agents.contains(where: \.id.isPlatformSpeaker) }
    /// Sessions merged under a platform or project speaker, for display.
    public func mergedSessions(of speaker: AgentIdentity) -> [AgentProfile] {
        guard speaker.isPlatformSpeaker || speaker.isProjectSpeaker else { return [] }
        let projects = Set(snapshot.agents.lazy.filter(\.id.isProjectSpeaker).map(\.id))
        return snapshot.agents.filter { $0.id.usesPlatformSpeaker && $0.id.source == speaker.source && Self.speaker(of: $0, projects: projects) == speaker }
    }

    /// The speaker that voices `identity`: its project speaker when it has one, else its platform speaker.
    public func speaker(of identity: AgentIdentity) -> AgentIdentity {
        guard identity.usesPlatformSpeaker else { return identity }
        guard let project = snapshot.agents.first(where: { $0.id == identity })?.project else { return identity.speaker }
        let speaker = AgentIdentity.projectSpeaker(identity.source, project: project)
        return snapshot.agents.contains(where: { $0.id == speaker }) ? speaker : identity.speaker
    }
    /// Batch form of `speaker(of:)` for one pass over many profiles.
    static func speaker(of profile: AgentProfile, projects: Set<AgentIdentity>) -> AgentIdentity {
        guard profile.id.usesPlatformSpeaker else { return profile.id }
        if let project = profile.project {
            let speaker = AgentIdentity.projectSpeaker(profile.id.source, project: project)
            if projects.contains(speaker) { return speaker }
        }
        return profile.id.speaker
    }
    /// Speaker for every profile, for callers that walk all reports or agents.
    public func speakerMap() -> [AgentIdentity: AgentIdentity] {
        let projects = Set(snapshot.agents.lazy.filter(\.id.isProjectSpeaker).map(\.id))
        return Dictionary(snapshot.agents.map { ($0.id, Self.speaker(of: $0, projects: projects)) }, uniquingKeysWith: { first, _ in first })
    }

    /// Fixes a session's project at the first working directory seen (#176) and creates the
    /// project speaker with a voice no other speaker of the platform uses yet. Later
    /// directories never move the session. No-op for other sources and unknown sessions.
    public func assignProject(workingDirectory: String?, to identity: AgentIdentity) throws {
        guard AgentIdentity.projectSpeakerSources.contains(identity.source), identity.usesPlatformSpeaker,
              let workingDirectory, let index = snapshot.agents.firstIndex(where: { $0.id == identity }),
              snapshot.agents[index].project == nil, let project = ProjectKey.resolve(workingDirectory) else { return }
        try ensurePlatformSpeakers()
        let speaker = AgentIdentity.projectSpeaker(identity.source, project: project.key)
        let newSpeaker = snapshot.agents.contains(where: { $0.id == speaker }) ? nil : projectSpeakerProfile(speaker, name: project.name)
        try update { state in
            guard let index = state.agents.firstIndex(where: { $0.id == identity }), state.agents[index].project == nil else { return }
            state.agents[index].project = project.key
            if let newSpeaker, !state.agents.contains(where: { $0.id == speaker }) { state.agents.append(newSpeaker) }
        }
    }
    private func projectSpeakerProfile(_ id: AgentIdentity, name: String) -> AgentProfile {
        var profile = AgentProfile(id: id, name: "\(PlatformSpeakerNames.name(id.source)) · \(name)", voice: defaultVoice)
        profile.overridesDefaults = false
        let platform = snapshot.agents.first(where: { $0.id == .platformSpeaker(id.source) }).map(resolvedProfile)
        let base = platform?.voice ?? defaultVoice
        var seen = Set<String>()
        let choices = ([base] + (availableVoices?() ?? [])).filter {
            $0.provider == base.provider && $0.language == base.language && $0.model == base.model && seen.insert($0.voiceID).inserted
        }
        let siblings = snapshot.agents.filter { $0.id.source == id.source && ($0.id.isPlatformSpeaker || $0.id.isProjectSpeaker) }
        let used = Set(siblings.map { resolvedProfile($0).voice.voiceID })
        var assigned = base
        assigned.voiceID = choices.first(where: { !used.contains($0.voiceID) })?.voiceID ?? choices[siblings.count % choices.count].voiceID
        profile.automaticVoice = assigned
        return profile
    }
}
