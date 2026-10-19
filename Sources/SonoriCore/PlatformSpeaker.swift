import Foundation

/// One fixed speaker per platform, as `Platform.speakerPolicy` says: per-agent platforms
/// (Grok Bot roles) keep every agent, project platforms add one speaker per platform × project (#176).
/// Session-level profiles stay stored untouched; they are shown under their speaker
/// and take voice, style, rule and reading from it.
extension AgentIdentity {
    public static let platformSpeakerScope = "platform"
    public static let projectSpeakerScope = "project"
    public static func platformSpeaker(_ source: String) -> AgentIdentity {
        AgentIdentity(source: source, accountScope: platformSpeakerScope, stableAgentID: source)
    }
    public static func projectSpeaker(_ source: String, project: String) -> AgentIdentity {
        AgentIdentity(source: source, accountScope: projectSpeakerScope, stableAgentID: project)
    }
    public var isPlatformSpeaker: Bool { accountScope == Self.platformSpeakerScope && stableAgentID == source }
    public var isProjectSpeaker: Bool { accountScope == Self.projectSpeakerScope }
    /// True for a session or agent merged into a platform or project speaker; false for the
    /// speakers themselves and for per-agent platforms (Grok Bot roles).
    public var isMergedSession: Bool { Platform.named(source)?.speakerPolicy != .perAgent && !isPlatformSpeaker && !isProjectSpeaker }
    /// The platform speaker of a merged session, else the identity itself. It ignores project
    /// speakers: `InboxStore.speaker(of:)` gives the speaker that actually voices a session.
    public var platformSpeakerID: AgentIdentity { isMergedSession ? .platformSpeaker(source) : self }
}

@MainActor extension InboxStore {
    /// Creates the missing platform speaker for every merged source. Never removes or edits
    /// session profiles. A new speaker follows the platform defaults until it is edited.
    public func ensurePlatformSpeakers() throws {
        let missing = Set(snapshot.agents.filter(\.id.isMergedSession).map(\.id.source))
            .filter { source in !snapshot.agents.contains { $0.id == .platformSpeaker(source) } }
        guard !missing.isEmpty else { return }
        try update { state in
            for source in missing.sorted() { state.agents.append(Self.platformSpeakerProfile(source, voice: defaultVoice)) }
        }
    }
    static func platformSpeakerProfile(_ source: String, voice: VoiceProfile) -> AgentProfile {
        var profile = AgentProfile(id: .platformSpeaker(source), name: Platform.name(of: source), voice: voice)
        profile.overridesDefaults = false
        profile.retainsSession = true
        return profile
    }
    /// Who voices which profile in the current snapshot; built once per snapshot change.
    public var speakers: SpeakerDirectory {
        if let speakerCache { return speakerCache }
        let directory = SpeakerDirectory(agents: snapshot.agents)
        speakerCache = directory
        return directory
    }
    /// Sessions merged under a platform or project speaker, for display.
    public func mergedSessions(of speaker: AgentIdentity) -> [AgentProfile] { speakers.members(of: speaker) }
    /// The speaker that voices `identity`: its project speaker when it has one, else its platform speaker.
    public func speaker(of identity: AgentIdentity) -> AgentIdentity { speakers.speaker(of: identity) }

    /// Fixes a session's project at the first working directory seen (#176) and creates the
    /// project speaker with a voice no other speaker of the platform uses yet. Later
    /// directories never move the session. No-op for other sources and unknown sessions.
    public func assignProject(workingDirectory: String?, to identity: AgentIdentity) throws {
        guard Platform.named(identity.source)?.speakerPolicy == .project, identity.isMergedSession,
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
        var profile = AgentProfile(id: id, name: "\(Platform.name(of: id.source)) · \(name)", voice: defaultVoice)
        profile.overridesDefaults = false
        let platform = snapshot.agents.first(where: { $0.id == .platformSpeaker(id.source) }).map(resolvedProfile)
        let base = platform?.voice ?? defaultVoice
        let choices = Self.voiceChoices(like: base, among: availableVoices?() ?? [])
        let siblings = snapshot.agents.filter { $0.id.source == id.source && ($0.id.isPlatformSpeaker || $0.id.isProjectSpeaker) }
        let used = Set(siblings.map { resolvedProfile($0).voice.voiceID })
        var assigned = base
        assigned.voiceID = choices.first(where: { !used.contains($0.voiceID) })?.voiceID ?? choices[siblings.count % choices.count].voiceID
        profile.automaticVoice = assigned
        return profile
    }
}
