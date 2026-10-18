import Foundation

/// One fixed speaker per platform, except Grok Bot, whose bots (roles) are separate speakers.
/// Session-level profiles stay stored untouched; they are shown under their platform speaker
/// and take voice, style, rule and reading from it.
extension AgentIdentity {
    public static let platformSpeakerScope = "platform"
    /// Sources whose every agent is its own speaker.
    public static let perAgentSpeakerSources: Set<String> = ["grok-bot-cache"]
    public static func platformSpeaker(_ source: String) -> AgentIdentity {
        AgentIdentity(source: source, accountScope: platformSpeakerScope, stableAgentID: source)
    }
    public var isPlatformSpeaker: Bool { accountScope == Self.platformSpeakerScope && stableAgentID == source }
    /// True for a session/agent that is merged into its platform's single speaker.
    public var usesPlatformSpeaker: Bool { !Self.perAgentSpeakerSources.contains(source) && !isPlatformSpeaker }
    /// The speaker this identity's reports are voiced by.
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
    /// Sessions merged under a platform speaker, for display.
    public func mergedSessions(of speaker: AgentIdentity) -> [AgentProfile] {
        guard speaker.isPlatformSpeaker else { return [] }
        return snapshot.agents.filter { $0.id.usesPlatformSpeaker && $0.id.source == speaker.source }
    }
}
