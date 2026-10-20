import Foundation

/// Settings changes the views ask for by name, so no view edits the snapshot's layout itself.
@MainActor extension InboxStore {
    /// The user has seen the session: it is no longer marked 「新会话」.
    public func acknowledgeNewSession(_ identity: AgentIdentity) throws {
        guard snapshot.agents.contains(where: { $0.id == identity && $0.isNewSession == true }) else { return }
        try update { state in
            if let index = state.agents.firstIndex(where: { $0.id == identity }) { state.agents[index].isNewSession = false }
        }
    }
    /// Platform-wide voice, rule and reading that its unedited speakers follow.
    public func updatePlatformDefaults(for source: String, _ change: (inout PlatformDefaults) -> Void) throws {
        try update { state in
            var prefs = state.sourcePreferences ?? SourcePreferences()
            var all = prefs.defaults ?? [:]
            var value = all[source] ?? PlatformDefaults()
            let previousVoice = value.voice
            change(&value)
            if value.voice != previousVoice,
               let index = state.agents.firstIndex(where: { $0.id == .platformSpeaker(source) }) {
                markComboEdit(.voice, in: &state.agents[index])
            }
            all[source] = value; prefs.defaults = all; state.sourcePreferences = prefs
        }
    }
    /// The reading every platform without its own reading follows.
    public func updateDefaultReading(_ change: (inout ReadingSettings) -> Void) throws {
        try update { state in
            var reading = state.milestoneReading ?? ReadingSettings(); change(&reading); state.milestoneReading = reading
        }
    }
    public func setAutomatic(_ enabled: Bool) throws { try update { $0.automatic = enabled } }
    /// Keys of `verifiedConnections`: one per voice provider, one for the summary service.
    public static func voiceConnectionKey(_ provider: String) -> String { "voice:" + provider }
    public static let summaryConnectionKey = "summary"
    /// When the connection last passed its test, or nil when never or since its configuration changed (#237).
    public func connectionVerified(_ key: String) -> Date? { snapshot.verifiedConnections?[key] }
    public func setConnectionVerified(_ key: String, at date: Date?) throws {
        try update { state in
            var all = state.verifiedConnections ?? [:]
            all[key] = date
            state.verifiedConnections = all.isEmpty ? nil : all
        }
    }
    /// Whether the start of a turn is spoken as well as its end.
    public func setAnnouncesTurnStart(_ enabled: Bool) throws {
        try update { state in
            var prefs = state.sourcePreferences ?? SourcePreferences(); prefs.turnStartAnnouncements = enabled; state.sourcePreferences = prefs
        }
    }
    /// Whether the end of a turn is spoken.
    public func setAnnouncesTurnFinish(_ enabled: Bool) throws {
        try update { state in
            var prefs = state.sourcePreferences ?? SourcePreferences(); prefs.turnFinishAnnouncements = enabled; state.sourcePreferences = prefs
        }
    }
    /// Prefix mode, custom phrase, introduction switch and muted speakers (设置 › 播报).
    public func updateAnnouncements(_ change: (inout AnnouncementPreferences) -> Void) throws {
        try update { state in
            var value = state.announcements ?? AnnouncementPreferences(); change(&value); state.announcements = value
        }
    }
    public var announcements: AnnouncementPreferences { snapshot.announcements ?? AnnouncementPreferences() }
    /// Silences or restores a speaker (project or platform); its sessions' reports still arrive.
    public func setMuted(_ muted: Bool, speaker: AgentIdentity, now: Date = .now) throws {
        try updateAnnouncements { $0.setMuted(muted, speaker, now: now) }
    }
    public func isMuted(_ speaker: AgentIdentity) -> Bool { announcements.isMuted(speaker) }
    /// A speaker's own prefix (empty follows the global mode) without touching its voice inheritance.
    public func setPrefix(_ prefix: String?, for identity: AgentIdentity) throws {
        try update { state in
            guard let index = state.agents.firstIndex(where: { $0.id == identity }) else { throw InboxFailure.missingAgent }
            let trimmed = prefix?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            state.agents[index].prefix = trimmed.isEmpty ? nil : trimmed
        }
    }
    /// A speaker's own introduction switch; nil follows the global one.
    public func setIntroducesSession(_ enabled: Bool?, for identity: AgentIdentity) throws {
        try update { state in
            guard let index = state.agents.firstIndex(where: { $0.id == identity }) else { throw InboxFailure.missingAgent }
            state.agents[index].introducesSession = enabled
        }
    }
    /// The global persona; nil reads plainly. Speakers with their own persona keep it.
    public func setPersona(_ id: String?) throws { try update { $0.persona = id?.isEmpty == true ? nil : id } }
    /// Changes only the parts given.
    public func setQuietHours(enabled: Bool? = nil, start: Int? = nil, end: Int? = nil) throws {
        try update { state in
            if let enabled { state.quietHoursEnabled = enabled }
            if let start { state.quietStart = start }
            if let end { state.quietEnd = end }
        }
    }
    public func updateVoiceProviderSettings(_ provider: String, _ change: (inout VoiceProviderSettings) -> Void) throws {
        try update { state in
            var all = state.voiceProviderSettings ?? [:]
            var item = all[provider] ?? VoiceProviderSettings(); change(&item)
            all[provider] = item; state.voiceProviderSettings = all
        }
    }
}
