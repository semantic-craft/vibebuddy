import Foundation

public struct PlatformDefaults: Codable, Equatable, Sendable {
    public var voice: VoiceProfile?
    public var milestoneRule: MilestoneRule?
    public var reading: ReadingSettings?
    public var automaticallySeparateVoices: Bool?
    public init() {}
}

@MainActor extension InboxStore {
    /// One resolution point for enqueue, preview and presentation. Queued jobs remain frozen.
    public func resolvedProfile(_ profile: AgentProfile) -> AgentProfile {
        // Merged sessions speak with their platform speaker's voice, style, rule and reading.
        // Only after migration (ensurePlatformSpeakers) has created the speaker.
        if profile.id.isMergedSession, let speaker = snapshot.agents.first(where: { $0.id == speaker(of: profile.id) }) {
            return profile.speaking(like: resolvedProfile(speaker))
        }
        // An unedited project speaker speaks like its platform speaker in its own voice.
        if profile.id.isProjectSpeaker, !profile.hasOverrides,
           let platform = snapshot.agents.first(where: { $0.id == .platformSpeaker(profile.id.source) }) {
            var result = profile.speaking(like: resolvedProfile(platform))
            if let voice = profile.automaticVoice, voice.voiceID != result.voice.voiceID,
               voice.provider == result.voice.provider, voice.language == result.voice.language, voice.model == result.voice.model {
                result.voice.voiceID = voice.voiceID; result.catalogVoice = nil
            }
            return result
        }
        let defaults = snapshot.sourcePreferences?.defaults?[profile.id.source]
        var result = profile
        if !profile.hasOverrides {
            result.voice = defaults?.voice ?? defaultVoice
            if defaults?.automaticallySeparateVoices == true, let voice = profile.automaticVoice,
               voice.provider == result.voice.provider, voice.language == result.voice.language, voice.model == result.voice.model {
                result.voice.voiceID = voice.voiceID
            }
            result.catalogVoice = nil
            result.milestoneRule = defaults?.milestoneRule ?? MilestoneRule()
            result.reading = defaults?.reading
        }
        result.reading = result.reading ?? defaults?.reading ?? snapshot.milestoneReading ?? ReadingSettings()
        return result
    }

    public func inheritedReading(for source: String) -> ReadingSettings {
        snapshot.sourcePreferences?.defaults?[source]?.reading ?? snapshot.milestoneReading ?? ReadingSettings()
    }

    public func setOverrides(_ enabled: Bool, for identity: AgentIdentity) throws {
        guard let profile = snapshot.agents.first(where: { $0.id == identity }) else { throw InboxFailure.missingAgent }
        var updated = enabled ? resolvedProfile(profile) : profile
        updated.overridesDefaults = enabled
        if !enabled { updated.automaticVoice = nil }
        try save(updated)
    }

    /// Called only for a newly confirmed speaker. Group membership never selects a voice.
    public func newProfile(id: AgentIdentity, name: String, availableVoices: [VoiceProfile]) -> AgentProfile {
        var profile = AgentProfile(id: id, name: name, voice: defaultVoice)
        profile.overridesDefaults = false
        let defaults = snapshot.sourcePreferences?.defaults?[id.source]
        let base = defaults?.voice ?? defaultVoice
        if defaults?.automaticallySeparateVoices == true {
            let choices = Self.voiceChoices(like: base, among: availableVoices)
            let count = snapshot.agents.filter { $0.id.source == id.source }.count
            var assigned = base
            assigned.voiceID = choices[count % choices.count].voiceID
            profile.automaticVoice = assigned
        }
        return profile
    }
    /// `base` first, then each other voice of the same provider, language and model, without repeats.
    static func voiceChoices(like base: VoiceProfile, among voices: [VoiceProfile]) -> [VoiceProfile] {
        var seen = Set<String>()
        return ([base] + voices).filter {
            $0.provider == base.provider && $0.language == base.language && $0.model == base.model && seen.insert($0.voiceID).inserted
        }
    }
}

extension AgentProfile {
    /// This profile with `speaker`'s voice, style, rule, reading and chime.
    func speaking(like speaker: AgentProfile) -> AgentProfile {
        var result = self
        result.voice = speaker.voice; result.catalogVoice = speaker.catalogVoice
        result.milestoneRule = speaker.milestoneRule; result.reading = speaker.reading
        result.chime = speaker.chime
        // Announcement words are the speaker's unless this profile set its own.
        if result.prefix?.isEmpty ?? true { result.prefix = speaker.prefix }
        if result.introducesSession == nil { result.introducesSession = speaker.introducesSession }
        return result
    }
}
