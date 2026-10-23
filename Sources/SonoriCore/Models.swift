import CryptoKit
import Foundation

public struct AgentIdentity: Codable, Hashable, Sendable {
    public var source: String
    public var accountScope: String
    public var stableAgentID: String
    public init(source: String, accountScope: String, stableAgentID: String) {
        self.source = source; self.accountScope = accountScope; self.stableAgentID = stableAgentID
    }
}

public struct VoiceProfile: Codable, Equatable, Sendable {
    public var provider: String
    public var model: String?
    public var allowsFallback: Bool
    public var voiceID: String
    public var language: String
    public var rate: Float
    public var volume: Float
    /// Persona id (`Persona.id`); nil follows the global persona (`InboxSnapshot.persona`).
    /// Optional so stored profiles from before personas decode unchanged.
    public var style: String?
    /// Delivery preset id (`DeliveryPreset.id`) or `DeliveryPreset.customID`; nil follows the
    /// persona's own delivery (#261).
    public var delivery: String?
    /// The direction sent verbatim when `delivery` is custom.
    public var deliveryCue: String?
    public init(voiceID: String, language: String, rate: Float = 0.5, volume: Float = 1, provider: String = "system", model: String? = nil, allowsFallback: Bool = false) {
        self.provider = provider; self.model = model; self.allowsFallback = allowsFallback
        self.voiceID = voiceID; self.language = language; self.rate = rate; self.volume = volume
    }
    enum CodingKeys: String, CodingKey { case provider, model, allowsFallback, voiceID, language, rate, volume, style, delivery, deliveryCue }
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        provider = try c.decodeIfPresent(String.self, forKey: .provider) ?? "system"
        model = try c.decodeIfPresent(String.self, forKey: .model)
        allowsFallback = try c.decodeIfPresent(Bool.self, forKey: .allowsFallback) ?? false
        voiceID = try c.decode(String.self, forKey: .voiceID)
        language = try c.decode(String.self, forKey: .language)
        rate = try c.decode(Float.self, forKey: .rate)
        volume = try c.decode(Float.self, forKey: .volume)
        style = try c.decodeIfPresent(String.self, forKey: .style)
        delivery = try c.decodeIfPresent(String.self, forKey: .delivery)
        deliveryCue = try c.decodeIfPresent(String.self, forKey: .deliveryCue)
    }
    public func binding(_ catalog: LineupVoice?) -> Self {
        guard let catalog else { return self }
        var result = self
        result.provider = catalog.provider; result.model = catalog.model
        result.voiceID = catalog.voiceID; result.language = catalog.language
        return result
    }

}

public struct AgentProfile: Codable, Equatable, Identifiable, Sendable {
    public static let defaultSystemVoice = VoiceProfile(voiceID: "system-default", language: "zh-CN")
    public var id: AgentIdentity
    public var name: String {
        didSet {
            if name != oldValue { retainsSession = true; sessionEnded = false }
        }
    }
    public var voice: VoiceProfile
    public var automatic = true
    public var reading: ReadingSettings?
    public var department = "未分组"
    public var avatar = ""
    public var chime = "未设置"
    public var milestoneRule = MilestoneRule()
    public var catalogVoice: LineupVoice?
    /// nil: legacy explicit binding; false: follow platform; true: user override.
    public var overridesDefaults: Bool?
    /// Legacy automatic allocation, read only for upgrade cleanup. New projects follow the platform.
    public var automaticVoice: VoiceProfile?
    public var joinedAt: Date?
    public var isNewSession: Bool?
    /// Session profiles only: the `ProjectKey.key` fixed at the first report with a working
    /// directory. Nil keeps the session under its platform speaker.
    public var project: String?
    public var sessionEnded: Bool?
    /// Sticky exemption after a user customizes the speaker, including rename/group/mute.
    public var retainsSession: Bool?
    /// Words this speaker opens every announcement with; nil or empty follows the global prefix mode.
    public var prefix: String?
    /// Whether a session under this speaker introduces itself first; nil follows the global switch.
    public var introducesSession: Bool?
    /// The quick preset last applied (`QuickPreset.id`, #264); nil is 「自定组合」, including every profile from before.
    public var presetID: String?
    /// The fields `presetID` actually filled in (a persona card keeps the voice when it has no recommendation).
    public var presetFields: [ComboField]?
    /// Fields changed on their own since `presetID` was applied; the drawer badges them 「已单独改」.
    public var presetEdits: [ComboField]?
    /// Whether this profile chose its own voice (the `overridesDefaults` flag); a legacy profile
    /// without the flag counts as having chosen when it saved anything (#244).
    public var overridesVoice: Bool { overridesDefaults ?? hasSavedChoices() }
    /// The fields this profile sets itself; every other field follows its speaker or platform (#238).
    public var overriddenFields: [OverriddenField] {
        var fields: [OverriddenField] = []
        if overridesVoice { fields.append(.voice) }
        if voice.style != nil { fields.append(.persona) }
        if voice.delivery != nil { fields.append(.delivery) }
        if reading != nil { fields.append(.reading) }
        if milestoneRule != MilestoneRule() { fields.append(.rule) }
        return fields
    }
    public var hasOverrides: Bool { !overriddenFields.isEmpty }
    public func hasDefaultName(reports: [Report] = []) -> Bool {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty || trimmed.caseInsensitiveCompare(id.stableAgentID) == .orderedSame
            || trimmed == "#\(id.stableAgentID.suffix(6))"
            || trimmed == Platform.name(of: id.source)
            || trimmed.hasSuffix(" · 会话") {
            return true
        }
        let title = Platform.name(of: id.source)
        if trimmed == "\(title) · \(id.stableAgentID)" || trimmed == "\(title) · \(id.stableAgentID.suffix(6))" { return true }
        if let firstContext = reports.filter({ $0.agent == id }).min(by: { $0.occurredAt < $1.occurredAt })?.requirementContext,
           let derived = SessionTitle.userMessage(firstContext),
           trimmed == derived || trimmed == SessionTitle.displayName(title: derived) {
            return true
        }
        return false
    }
    public func hasSavedChoices(defaultVoice: VoiceProfile = Self.defaultSystemVoice, reports: [Report] = []) -> Bool {
        if overridesDefaults == true || retainsSession == true || catalogVoice != nil || !automatic
            || reading != nil || milestoneRule != MilestoneRule() || !avatar.isEmpty
            || (!department.isEmpty && department != "未分组")
            || (voice != defaultVoice && voice != Self.defaultSystemVoice) {
            return true
        }
        if overridesDefaults == nil && !hasDefaultName(reports: reports) {
            return true
        }
        return false
    }
    enum CodingKeys: String, CodingKey { case id, name, voice, automatic, reading, department, avatar, chime, milestoneRule, catalogVoice, overridesDefaults, automaticVoice, joinedAt, isNewSession, sessionEnded, retainsSession, project, prefix, introducesSession, presetID, presetFields, presetEdits }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(AgentIdentity.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        voice = try c.decode(VoiceProfile.self, forKey: .voice)
        automatic = try c.decodeIfPresent(Bool.self, forKey: .automatic) ?? true
        reading = try c.decodeIfPresent(ReadingSettings.self, forKey: .reading)
        department = try c.decodeIfPresent(String.self, forKey: .department) ?? "未分组"
        avatar = try c.decodeIfPresent(String.self, forKey: .avatar) ?? ""
        chime = try c.decodeIfPresent(String.self, forKey: .chime) ?? "未设置"
        milestoneRule = try c.decodeIfPresent(MilestoneRule.self, forKey: .milestoneRule) ?? MilestoneRule()
        catalogVoice = try c.decodeIfPresent(LineupVoice.self, forKey: .catalogVoice)
        overridesDefaults = try c.decodeIfPresent(Bool.self, forKey: .overridesDefaults)
        automaticVoice = try c.decodeIfPresent(VoiceProfile.self, forKey: .automaticVoice)
        joinedAt = try c.decodeIfPresent(Date.self, forKey: .joinedAt)
        isNewSession = try c.decodeIfPresent(Bool.self, forKey: .isNewSession)
        sessionEnded = try c.decodeIfPresent(Bool.self, forKey: .sessionEnded)
        retainsSession = try c.decodeIfPresent(Bool.self, forKey: .retainsSession)
        project = try c.decodeIfPresent(String.self, forKey: .project)
        prefix = try c.decodeIfPresent(String.self, forKey: .prefix)
        introducesSession = try c.decodeIfPresent(Bool.self, forKey: .introducesSession)
        presetID = try c.decodeIfPresent(String.self, forKey: .presetID)
        // A field a newer build adds must not make the whole state file undecodable here.
        presetFields = try c.decodeIfPresent([String].self, forKey: .presetFields)?.compactMap(ComboField.init(rawValue:))
        presetEdits = try c.decodeIfPresent([String].self, forKey: .presetEdits)?.compactMap(ComboField.init(rawValue:))
    }
    public init(id: AgentIdentity, name: String, voice: VoiceProfile) {
        self.id = id; self.name = name; self.voice = voice
    }
}

/// A speaker setting that can be set on the speaker itself instead of inherited.
public enum OverriddenField: String, CaseIterable, Sendable {
    case voice, persona, delivery, reading, rule
    public var label: String { switch self { case .voice: "音色"; case .persona: "人设"; case .delivery: "演绎"; case .reading: "朗读方式"; case .rule: "提示规则" } }
}

public enum PlaybackState: String, Codable, Sendable {
    case unplayed, queued, playing, played, skipped, failed
}

public struct Report: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nativeID: String
    public let agent: AgentIdentity
    public internal(set) var text: String
    public let occurredAt: Date
    /// True explicitly marks an unavailable source time (occurredAt uses the existing zero sentinel).
    /// Nil preserves legacy records; their historical timestamps are not reinterpreted.
    public var sourceTimeUnknown: Bool?
    public var orderingDate: Date { sourceTimeUnknown == true ? receivedAt : occurredAt }
    public internal(set) var receivedAt: Date
    public let sourceStatus: String
    public var hookReceipt: HookReceipt?
    /// `.started` for the short line spoken when the agent took the prompt; nil is a finished turn.
    public var phase: TurnPhase?
    public var speakerName: String?
    public var requirementContext: String?
    public var isLiveReceipt: Bool?
    public var tier: ProgressTier?
    /// Nil preserves pre-policy snapshots; false prevents automatic speech, not manual replay.
    public var automaticEligible: Bool?
    public var processed: ProcessedText?
    public var textFailure: String?
    public var summary: String?
    public var playback: PlaybackState = .unplayed
    public var failure: String?
    public var actualVoice: VoiceProfile?
    public var voiceFallback: String?
    public var title: String { String(text.split(separator: "\n").first.map(String.init)?.prefix(90) ?? "回报") }
    public init(nativeID: String, agent: AgentIdentity, text: String, occurredAt: Date, sourceStatus: String = "回报", receivedAt: Date = .now) {
        // Length-delimited encoding prevents delimiter collisions in identities.
        self.id = [agent.source, agent.accountScope, agent.stableAgentID, nativeID].map { "\($0.utf8.count):\($0)" }.joined()
        self.nativeID = nativeID; self.agent = agent; self.text = text
        self.occurredAt = occurredAt; self.receivedAt = receivedAt; self.sourceStatus = sourceStatus
    }
}

extension Report {
    /// Correlates a report's hook and playback lines in the system log without its prompt,
    /// session or turn ID: the first 4 bytes of a SHA-256 over all three.
    public static func logKey(source: String, session: String, nativeID: String) -> String {
        SHA256.hash(data: Data([source, session, nativeID].joined(separator: "\u{0}").utf8)).prefix(4).map { String(format: "%02x", $0) }.joined()
    }
    public var logKey: String { Self.logKey(source: agent.source, session: agent.stableAgentID, nativeID: nativeID) }
}

public struct SpeechJob: Codable, Equatable, Identifiable, Sendable {
    public let id: UUID
    public let reportID: String
    public var source: String?
    public let name: String
    public let text: String
    public var voice: VoiceProfile
    public var reading: ReadingSettings?
    public var textService: TextServiceSettings?
    public var requirementContext: String?
    public var tier: ProgressTier?
    public var chime: ProgressChime?
    public var preparedText: String?
    public var catalogVoice: LineupVoice?
    public var phase: TurnPhase?
    /// Spoken before the text instead of the name (`SpeechPrefix`); nil reads `name`.
    public var prefix: String?
    /// The session's one-time self-introduction, spoken in place of the prefix.
    public var introduction: String?
    public init(report: Report, profile: AgentProfile, textService: TextServiceSettings? = nil, automatic: Bool = false, defaultReading: ReadingSettings? = nil, defaultPersona: String? = nil, personas: PersonaCatalog = .empty) {
        source = report.agent.source
        phase = report.phase
        tier = automatic ? profile.milestoneRule.tier(for: report) : .milestone
        chime = ProgressChime(rawValue: profile.chime) ?? .bell
        requirementContext = RequirementContext.bounded(report.requirementContext)
        catalogVoice = profile.catalogVoice
        reading = (profile.reading ?? defaultReading)?.resolved(for: profile.voice.binding(profile.catalogVoice).language)
        if profile.milestoneRule.announcement == nil && profile.milestoneRule.alwaysRead { reading = reading ?? ReadingSettings(); reading?.summary = false }
        self.textService = textService
        id = UUID(); reportID = report.id; name = profile.name; text = report.text; voice = profile.voice.binding(profile.catalogVoice)
        // The job freezes the persona it was queued with, like its voice and reading.
        if voice.style == nil { voice.style = defaultPersona }
        if report.phase == .started {
            // Spoken as is, in the reading language: no summary, no translation, no model call.
            let language = TurnOpening.language(reading: reading, voiceLanguage: voice.language)
            preparedText = TurnOpening.line(personas[voice.style], language, seed: report.nativeID)
            reading?.summary = false
        } else if report.agent.source == HerdrFeed.source,
                  let line = HerdrFeed.line(nativeID: report.nativeID, language: TurnOpening.language(reading: reading, voiceLanguage: voice.language)) {
            // A Herdr finish or wait is a fixed status line: no summary, no model call.
            preparedText = line
            reading?.summary = false
        }
    }
}

public struct InboxSnapshot: Codable, Equatable, Sendable {
    public var onboarding: OnboardingProgress?
    public var textService: TextServiceSettings?
    /// When each connection last passed its test (`voice:<provider>` or `summary`); cleared when its configuration changes (#237).
    public var verifiedConnections: [String: Date]?
    public var milestoneReading: ReadingSettings?
    public var sourcePreferences: SourcePreferences?
    public var favoriteVoices: [String]?
    public var lineupDepartments: [String]?
    public var voiceProviderSettings: [String: VoiceProviderSettings]?
    /// The persona every speaker without its own follows; nil reads plainly.
    public var persona: String?
    /// Set once #261's load-time pin of persona voices has run (`InboxStore.pinPersonaVoices`).
    public var personaVoicesPinned: Bool?
    /// Platform defaults are the sole voice owner; marks the one-time legacy conflict migration.
    public var platformVoicesUnified: Bool?
    /// Prefix, introduction and muted speakers (设置 › 播报); nil is the default rule set.
    public var announcements: AnnouncementPreferences?
    public var sourceReportAliases: [String: String]?
    public var version = InboxPersistence.version
    public var agents: [AgentProfile] = []
    public var reports: [Report] = []
    public var queue: [SpeechJob] = []
    /// Pausing is for this run only: a relaunch always starts listening (#236).
    public var paused = false
    public var automatic = true
    public var quietHoursEnabled = false
    public var quietStart = 22
    public var quietEnd = 8
    public init() {}
    public func isQuiet(at date: Date) -> Bool {
        guard quietHoursEnabled else { return false }
        let hour = Calendar.current.component(.hour, from: date)
        return quietStart <= quietEnd ? (quietStart..<quietEnd).contains(hour) : hour >= quietStart || hour < quietEnd
    }
}

/// Non-secret routing settings only. Keys are never encoded in the inbox.
public struct VoiceProviderSettings: Codable, Equatable, Sendable {
    public var qwenUseIntl = false
    public init() {}
}
