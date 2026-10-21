import Foundation

/// One fixed speaker per platform, as `Platform.speakerPolicy` says; project platforms add one
/// speaker per platform × project (#176).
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
    /// True for a session merged into a platform or project speaker; false for the speakers themselves.
    public var isMergedSession: Bool { !isPlatformSpeaker && !isProjectSpeaker }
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
    /// project speaker that follows the platform voice. Later
    /// directories never move the session. No-op for other sources and unknown sessions.
    public func assignProject(workingDirectory: String?, to identity: AgentIdentity) throws {
        try assignProject(workingDirectory.flatMap(ProjectKey.resolve), to: identity)
    }
    /// The same for a project the platform names itself (a Grok Bot bot).
    public func assignProject(_ project: ProjectKey?, to identity: AgentIdentity) throws {
        guard Platform.named(identity.source)?.speakerPolicy == .project, identity.isMergedSession,
              let project, let index = snapshot.agents.firstIndex(where: { $0.id == identity }),
              snapshot.agents[index].project == nil else { return }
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
        return profile
    }
}
