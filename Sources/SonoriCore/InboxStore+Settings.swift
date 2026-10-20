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
            var value = all[source] ?? PlatformDefaults(); change(&value)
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
    /// Whether the start of a turn is spoken as well as its end.
    public func setAnnouncesTurnStart(_ enabled: Bool) throws {
        try update { state in
            var prefs = state.sourcePreferences ?? SourcePreferences(); prefs.turnStartAnnouncements = enabled; state.sourcePreferences = prefs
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
