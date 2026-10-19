import Foundation

/// Who voices each profile in one snapshot: a merged session speaks as its project speaker
/// when that speaker exists, else as its platform speaker; every other profile speaks as itself.
public struct SpeakerDirectory: Sendable {
    private let speakers: [AgentIdentity: AgentIdentity]
    private let profiles: [AgentProfile]

    public init(agents: [AgentProfile]) {
        let projects = Set(agents.lazy.filter(\.id.isProjectSpeaker).map(\.id))
        profiles = agents
        speakers = Dictionary(agents.map { profile in
            guard profile.id.isMergedSession else { return (profile.id, profile.id) }
            if let project = profile.project {
                let speaker = AgentIdentity.projectSpeaker(profile.id.source, project: project)
                if projects.contains(speaker) { return (profile.id, speaker) }
            }
            return (profile.id, profile.id.platformSpeakerID)
        }, uniquingKeysWith: { first, _ in first })
    }

    /// The speaker that voices `identity`. An unknown merged session falls back to its platform speaker.
    public func speaker(of identity: AgentIdentity) -> AgentIdentity {
        speakers[identity] ?? identity.platformSpeakerID
    }
    /// Sessions merged under a platform or project speaker, for display.
    public func members(of speaker: AgentIdentity) -> [AgentProfile] {
        guard speaker.isPlatformSpeaker || speaker.isProjectSpeaker else { return [] }
        return profiles.filter { $0.id.isMergedSession && speakers[$0.id] == speaker }
    }
    /// Adds each speaker's newest report from the sessions merged under it to `latest`
    /// (keyed by the profile that reported), keeping a speaker's own newer report.
    public func rollUp(_ latest: [AgentIdentity: Report]) -> [AgentIdentity: Report] {
        var result = latest
        for (agent, report) in latest where agent.isMergedSession {
            let speaker = speaker(of: agent)
            guard speaker != agent, speakers[speaker] != nil else { continue }
            if let current = result[speaker], current.orderingDate >= report.orderingDate { continue }
            result[speaker] = report
        }
        return result
    }
    /// Profiles to keep as if pinned: those pinned directly and merged sessions whose
    /// project speaker is pinned (a platform pin is honoured by `InboxRetention` itself).
    public func retentionPins(_ isPinned: (AgentIdentity) -> Bool) -> Set<AgentIdentity> {
        Set(profiles.map(\.id).filter { id in
            isPinned(id) || (id.isMergedSession && speakers[id].map { $0.isProjectSpeaker && isPinned($0) } == true)
        })
    }
}
