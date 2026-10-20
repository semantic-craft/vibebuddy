import Foundation

public struct PlatformDefaults: Codable, Equatable, Sendable {
    public var voice: VoiceProfile?
    public var milestoneRule: MilestoneRule?
    public var reading: ReadingSettings?
    /// nil means the platform's own policy: project platforms separate, the others do not (#176, #244).
    public var automaticallySeparateVoices: Bool?
    public init() {}
}

/// Where a speaker's voice comes from, for the lineup row and the drawer (#244).
public enum VoiceSource: Equatable, Sendable {
    /// Chosen on this speaker.
    case own
    /// Separated from its siblings automatically (设置 › 平台 「同平台自动错开音色」).
    case automatic
    /// Follows the named speaker's own choice (a session its project or platform speaker, a project speaker its platform speaker).
    case speaker(AgentIdentity)
    /// Follows 设置 › 平台 (or the global system voice).
    case platformDefault
}

/// The resolved profile plus how its voice was chosen.
public struct ResolvedSpeaker: Equatable, Sendable {
    public var profile: AgentProfile
    public var voiceSource: VoiceSource
}

@MainActor extension InboxStore {
    /// One resolution point for enqueue, preview and presentation. Queued jobs remain frozen.
    public func resolvedProfile(_ profile: AgentProfile) -> AgentProfile { resolve(profile).profile }

    /// Where `profile`'s voice comes from.
    public func voiceSource(of profile: AgentProfile) -> VoiceSource { resolve(profile).voiceSource }

    /// Whether new speakers of `source` get a voice no sibling uses (#176). nil follows the platform policy.
    public func separatesVoices(for source: String) -> Bool {
        snapshot.sourcePreferences?.defaults?[source]?.automaticallySeparateVoices ?? (Platform.named(source)?.speakerPolicy == .project)
    }

    /// Each field follows its own chain (#238): voice → speaker's choice → platform default,
    /// reading and rule → speaker's → platform default → global. A field set here stops there.
    func resolve(_ profile: AgentProfile) -> ResolvedSpeaker {
        // Merged sessions speak like their project or platform speaker (after ensurePlatformSpeakers created it).
        if profile.id.isMergedSession, let speaker = snapshot.agents.first(where: { $0.id == speaker(of: profile.id) }) {
            let base = resolve(speaker)
            return ResolvedSpeaker(profile: profile.speaking(like: base.profile), voiceSource: .speaker(speaker.id))
        }
        let platform = profile.id.isProjectSpeaker ? snapshot.agents.first(where: { $0.id == .platformSpeaker(profile.id.source) }).map(resolve) : nil
        let defaults = snapshot.sourcePreferences?.defaults?[profile.id.source]
        var result = profile
        var source: VoiceSource
        if profile.overridesVoice {
            source = .own
        } else if let platform {
            result.voice = platform.profile.voice; result.catalogVoice = platform.profile.catalogVoice
            source = platform.voiceSource == .own ? .speaker(platform.profile.id) : platform.voiceSource
        } else {
            result.voice = defaults?.voice ?? defaultVoice; result.catalogVoice = nil
            source = .platformDefault
        }
        if source != .own, separatesVoices(for: profile.id.source), let voice = profile.automaticVoice, voice.voiceID != result.voice.voiceID,
           voice.provider == result.voice.provider, voice.language == result.voice.language, voice.model == result.voice.model {
            result.voice.voiceID = voice.voiceID; result.catalogVoice = nil; source = .automatic
        }
        // Persona and delivery are independent of the voice binding; nil persona follows the
        // global one, nil delivery follows the persona's own (#261).
        result.voice.style = profile.voice.style
        result.voice.delivery = profile.voice.delivery; result.voice.deliveryCue = profile.voice.deliveryCue
        if profile.milestoneRule == MilestoneRule() { result.milestoneRule = platform?.profile.milestoneRule ?? defaults?.milestoneRule ?? MilestoneRule() }
        result.reading = profile.reading ?? platform?.profile.reading ?? defaults?.reading ?? snapshot.milestoneReading ?? ReadingSettings()
        if let platform {
            result.chime = platform.profile.chime
            if result.prefix?.isEmpty ?? true { result.prefix = platform.profile.prefix }
            if result.introducesSession == nil { result.introducesSession = platform.profile.introducesSession }
        }
        return ResolvedSpeaker(profile: result, voiceSource: source)
    }

    public func inheritedReading(for source: String) -> ReadingSettings {
        snapshot.sourcePreferences?.defaults?[source]?.reading ?? snapshot.milestoneReading ?? ReadingSettings()
    }

    /// true freezes every field as it resolves now; false clears every override and follows again.
    public func setOverrides(_ enabled: Bool, for identity: AgentIdentity) throws {
        guard let profile = snapshot.agents.first(where: { $0.id == identity }) else { throw InboxFailure.missingAgent }
        var updated = enabled ? resolvedProfile(profile) : profile
        updated.overridesDefaults = enabled
        if !enabled { updated.automaticVoice = nil; updated.catalogVoice = nil; updated.reading = nil; updated.milestoneRule = MilestoneRule(); updated.voice.style = nil; updated.voice.delivery = nil; updated.voice.deliveryCue = nil; updated.presetID = nil; updated.presetFields = nil; updated.presetEdits = nil }
        try save(updated)
    }

    /// Sets only the reading of `identity`; nil follows again. Choosing what it already inherits sets nothing (#238).
    public func setReading(_ reading: ReadingSettings?, for identity: AgentIdentity) throws {
        try setField(for: identity) { profile, resolved in
            if let reading, reading == resolved.reading { return }
            profile.reading = reading
        }
    }
    /// Sets only the milestone rule of `identity`; the default rule follows again. Choosing what it already inherits sets nothing (#238).
    public func setMilestoneRule(_ rule: MilestoneRule, for identity: AgentIdentity) throws {
        try setField(for: identity) { profile, resolved in
            if rule == resolved.milestoneRule { return }
            profile.milestoneRule = rule
        }
    }
    /// Changes the voice's rate, volume or fallback: the voice becomes this speaker's own, the other fields keep following.
    public func adjustVoice(for identity: AgentIdentity, _ change: (inout VoiceProfile) -> Void) throws {
        try setField(for: identity) { profile, resolved in
            var voice = resolved.voice; change(&voice)
            if voice == resolved.voice { return }
            // Persona and delivery are their own fields: changing only them is not a voice choice.
            var withoutStyle = voice; withoutStyle.style = resolved.voice.style
            withoutStyle.delivery = resolved.voice.delivery; withoutStyle.deliveryCue = resolved.voice.deliveryCue
            if voice.style != resolved.voice.style { markComboEdit(.persona, in: &profile) }
            if voice.delivery != resolved.voice.delivery || voice.deliveryCue != resolved.voice.deliveryCue { markComboEdit(.delivery, in: &profile) }
            if withoutStyle == resolved.voice {
                profile.voice.style = voice.style
                profile.voice.delivery = voice.delivery; profile.voice.deliveryCue = voice.deliveryCue
                return
            }
            if voice.voiceID != resolved.voice.voiceID || voice.provider != resolved.voice.provider { markComboEdit(.voice, in: &profile) }
            profile.voice = voice; profile.catalogVoice = resolved.catalogVoice; profile.overridesDefaults = true
        }
    }
    private func setField(for identity: AgentIdentity, _ change: (inout AgentProfile, AgentProfile) -> Void) throws {
        guard let profile = snapshot.agents.first(where: { $0.id == identity }) else { throw InboxFailure.missingAgent }
        var updated = profile
        // A legacy profile without the flag decides now whether its voice is its own, so saving a field cannot flip it.
        if updated.overridesDefaults == nil { updated.overridesDefaults = profile.overridesVoice }
        change(&updated, resolvedProfile(profile))
        guard resolvedProfile(updated) != resolvedProfile(profile) || updated.overriddenFields != profile.overriddenFields || updated.presetEdits != profile.presetEdits else { return }
        try save(updated)
    }

    /// Called only for a newly confirmed speaker. Group membership never selects a voice.
    public func newProfile(id: AgentIdentity, name: String, availableVoices: [VoiceProfile]) -> AgentProfile {
        var profile = AgentProfile(id: id, name: name, voice: defaultVoice)
        profile.overridesDefaults = false
        let defaults = snapshot.sourcePreferences?.defaults?[id.source]
        let base = defaults?.voice ?? defaultVoice
        if separatesVoices(for: id.source) {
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
