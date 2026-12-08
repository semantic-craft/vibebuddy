import Foundation

public enum HostIntent: Equatable, Sendable, Encodable {
    case setPlatformEnabled(platformId: String, enabled: Bool)
    case setPaused(Bool)
    case togglePause
    case skipPlayback
    case toggleQuiet(Bool)
    case pinSpeaker(speaker: SpeakerIdentity, pinned: Bool)
    case setSpeakerVoice(speaker: SpeakerIdentity, voiceId: String)
    case followPlatformVoice(SpeakerIdentity)
    case setSpeakerRate(speaker: SpeakerIdentity, rateMilli: UInt16)
    case setSpeakerVolume(speaker: SpeakerIdentity, volumeMilli: UInt16)
    case setSpeakerMuted(speaker: SpeakerIdentity, muted: Bool)
    case setCustomDeliveryCue(speaker: SpeakerIdentity, cue: String)
    case selectReadingShape(speaker: SpeakerIdentity, shape: SummaryForm)
    case retryReport(String)
    case openWindow(ShellWindowId)
    case closeWindow(ShellWindowId)
    case selectSettingsTab(SettingsTabId)
    case setLaunchAtLogin(Bool)
    case setShowTopCapsule(Bool)
    case setShowMenuBar(Bool)
    case setAutomaticSpeech(Bool)
    case setQuietHours(enabled: Bool, startHour: UInt8, endHour: UInt8)
    case setAnnouncesTurnFinish(Bool)
    case setPrefixMode(mode: PrefixMode, customPrefix: String)
    case previewAnnouncementSample
    case previewSpeaker(SpeakerIdentity)
    case triggerVoiceProviderAction(provider: VoiceProviderId, action: ProviderAction)
    case selectSummaryProvider(SummaryProvider)
    case selectSummaryForm(SummaryForm)
    case setGlobalPersona(String?)
    case setSpeakerPersona(speaker: SpeakerIdentity, personaId: String?)
    case previewPersona(String)
    case installPlatformHook(platformId: String)
    case uninstallPlatformHook(platformId: String)
    case completeOnboarding
    case deferOnboarding
    case setBroadcastMode(BroadcastMode)
    case setBulletinSurface(BulletinSurface)
    case setBulletinCapacity(BulletinCapacity)
    case setBulletinAnchor(CornerAnchor)
    case setBulletinStyle(prompt: String)
    case setDecisionTriageEnabled(Bool)
    case activateBulletinSlip(ConversationKey)
    case dismissBulletinSlip(ConversationKey)
    case clearVisitedBulletins
    case clearAllBulletins
    case setBulletinOverflowExpanded(Bool)
    case setNotchTrayExpanded(Bool)
    case setAutoCheckUpdates(Bool)
    case checkForUpdates
    case downloadUpdate
    case installUpdateAndRelaunch
    case dismissUpdateError
    case sendTestMobileBroadcast

    case selectLineupPlatform(String?)
    case setLineupLifecycleFilter(LineupLifecycleFilter)
    case setLineupSearchQuery(String)
    case selectLineupSpeaker(SpeakerIdentity?)
    case closeVoiceDrawer
    case selectDrawerTab(DrawerTabId)
    case toggleDrawerComboField(DrawerComboField)
    case setDrawerVoiceSearch(String)
    case clearSearchFocus
    case windowBecameKey(ShellWindowId)
    case openSettingsTo(tab: SettingsTabId?, platformId: String?)
    case openLineupTo(platformId: String?)
    case inspectSettingsPlatform(String?)
    case selectStatusFilter(StatusFilterId)
    case advanceOnboardingStep(OnboardingStep)
    case toggleMenuPanel
    case triggerShortcut(ShellShortcut)
    case applicationReopen(hasVisibleWindows: Bool)
    case ingestReport(reportId: String, speaker: SpeakerIdentity, isOpening: Bool, bodyText: String, occurredAtSecs: Int64)
    case playbackStarted(reportId: String, generation: UInt64)
    case playbackFinished(reportId: String, generation: UInt64)
    case playbackFailed(reportId: String, generation: UInt64, reasonCode: String)
    case dismissCapsule(generation: UInt64? = nil)

    private enum CodingKeys: String, CodingKey {
        case intent
        case platformId, enabled, paused, speaker, pinned, voiceId
        case rateMilli, volumeMilli, muted, cue, shape, reportId
        case window, tab, show, startHour, endHour, mode, customPrefix
        case provider, action, form, personaId, surface, capacity, anchor
        case prompt, conversationKey, expanded, filter, query, field
        case step, shortcut, hasVisibleWindows, event, transition, generation
    }

    private struct IngestEventPayload: Encodable {
        let reportId: String
        let agent: SpeakerIdentity
        let isOpening: Bool
        let bodyText: String
        let occurredAtSecs: Int64
        let receivedAtSecs: Int64
        let sourceTimeUnknown: Bool
    }

    private struct PlaybackTransitionPayload: Encodable {
        let transition: String
        let reportId: String
        let generation: UInt64
        let reasonCode: String?
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(intentTag, forKey: .intent)
        switch self {
        case .setPlatformEnabled(let platformId, let enabled):
            try c.encode(platformId, forKey: .platformId)
            try c.encode(enabled, forKey: .enabled)
        case .setPaused(let paused):
            try c.encode(paused, forKey: .paused)
        case .toggleQuiet(let enabled):
            try c.encode(enabled, forKey: .enabled)
        case .pinSpeaker(let speaker, let pinned):
            try c.encode(speaker, forKey: .speaker)
            try c.encode(pinned, forKey: .pinned)
        case .setSpeakerVoice(let speaker, let voiceId):
            try c.encode(speaker, forKey: .speaker)
            try c.encode(voiceId, forKey: .voiceId)
        case .followPlatformVoice(let speaker), .previewSpeaker(let speaker):
            try c.encode(speaker, forKey: .speaker)
        case .setSpeakerRate(let speaker, let rateMilli):
            try c.encode(speaker, forKey: .speaker)
            try c.encode(rateMilli, forKey: .rateMilli)
        case .setSpeakerVolume(let speaker, let volumeMilli):
            try c.encode(speaker, forKey: .speaker)
            try c.encode(volumeMilli, forKey: .volumeMilli)
        case .setSpeakerMuted(let speaker, let muted):
            try c.encode(speaker, forKey: .speaker)
            try c.encode(muted, forKey: .muted)
        case .setCustomDeliveryCue(let speaker, let cue):
            try c.encode(speaker, forKey: .speaker)
            try c.encode(cue, forKey: .cue)
        case .selectReadingShape(let speaker, let shape):
            try c.encode(speaker, forKey: .speaker)
            try c.encode(shape, forKey: .shape)
        case .retryReport(let reportId):
            try c.encode(reportId, forKey: .reportId)
        case .openWindow(let window), .closeWindow(let window), .windowBecameKey(let window):
            try c.encode(window, forKey: .window)
        case .selectSettingsTab(let tab):
            try c.encode(tab, forKey: .tab)
        case .setLaunchAtLogin(let enabled), .setShowTopCapsule(let enabled), .setAutomaticSpeech(let enabled),
             .setAnnouncesTurnFinish(let enabled), .setDecisionTriageEnabled(let enabled), .setAutoCheckUpdates(let enabled):
            try c.encode(enabled, forKey: .enabled)
        case .setShowMenuBar(let show):
            try c.encode(show, forKey: .show)
        case .setQuietHours(let enabled, let startHour, let endHour):
            try c.encode(enabled, forKey: .enabled)
            try c.encode(startHour, forKey: .startHour)
            try c.encode(endHour, forKey: .endHour)
        case .setPrefixMode(let mode, let customPrefix):
            try c.encode(mode, forKey: .mode)
            try c.encode(customPrefix, forKey: .customPrefix)
        case .triggerVoiceProviderAction(let provider, let action):
            try c.encode(provider, forKey: .provider)
            try c.encode(action, forKey: .action)
        case .selectSummaryProvider(let provider):
            try c.encode(provider, forKey: .provider)
        case .selectSummaryForm(let form):
            try c.encode(form, forKey: .form)
        case .setGlobalPersona(let personaId):
            try c.encode(personaId, forKey: .personaId)
        case .setSpeakerPersona(let speaker, let personaId):
            try c.encode(speaker, forKey: .speaker)
            try c.encode(personaId, forKey: .personaId)
        case .previewPersona(let personaId):
            try c.encode(personaId, forKey: .personaId)
        case .installPlatformHook(let platformId), .uninstallPlatformHook(let platformId):
            try c.encode(platformId, forKey: .platformId)
        case .setBroadcastMode(let mode):
            try c.encode(mode, forKey: .mode)
        case .setBulletinSurface(let surface):
            try c.encode(surface, forKey: .surface)
        case .setBulletinCapacity(let capacity):
            try c.encode(capacity, forKey: .capacity)
        case .setBulletinAnchor(let anchor):
            try c.encode(anchor, forKey: .anchor)
        case .setBulletinStyle(let prompt):
            try c.encode(prompt, forKey: .prompt)
        case .activateBulletinSlip(let conversationKey), .dismissBulletinSlip(let conversationKey):
            try c.encode(conversationKey, forKey: .conversationKey)
        case .setBulletinOverflowExpanded(let expanded), .setNotchTrayExpanded(let expanded):
            try c.encode(expanded, forKey: .expanded)
        case .selectLineupPlatform(let platformId), .inspectSettingsPlatform(let platformId):
            try c.encode(platformId, forKey: .platformId)
        case .setLineupLifecycleFilter(let filter):
            try c.encode(filter, forKey: .filter)
        case .setLineupSearchQuery(let query), .setDrawerVoiceSearch(let query):
            try c.encode(query, forKey: .query)
        case .selectLineupSpeaker(let speaker):
            try c.encode(speaker, forKey: .speaker)
        case .selectDrawerTab(let tab):
            try c.encode(tab, forKey: .tab)
        case .toggleDrawerComboField(let field):
            try c.encode(field, forKey: .field)
        case .openSettingsTo(let tab, let platformId):
            try c.encode(tab ?? .general, forKey: .tab)
            try c.encodeIfPresent(platformId, forKey: .platformId)
        case .openLineupTo(let platformId):
            try c.encodeIfPresent(platformId, forKey: .platformId)
        case .selectStatusFilter(let filter):
            try c.encode(filter, forKey: .filter)
        case .advanceOnboardingStep(let step):
            try c.encode(step, forKey: .step)
        case .triggerShortcut(let shortcut):
            try c.encode(shortcut, forKey: .shortcut)
        case .applicationReopen(let hasVisibleWindows):
            try c.encode(hasVisibleWindows, forKey: .hasVisibleWindows)
        case .ingestReport(let reportId, let speaker, let isOpening, let bodyText, let occurredAtSecs):
            try c.encode(
                IngestEventPayload(
                    reportId: reportId,
                    agent: speaker,
                    isOpening: isOpening,
                    bodyText: bodyText,
                    occurredAtSecs: occurredAtSecs,
                    receivedAtSecs: occurredAtSecs,
                    sourceTimeUnknown: false
                ),
                forKey: .event
            )
        case .playbackStarted(let reportId, let generation):
            try c.encode(PlaybackTransitionPayload(transition: "started", reportId: reportId, generation: generation, reasonCode: nil), forKey: .transition)
        case .playbackFinished(let reportId, let generation):
            try c.encode(PlaybackTransitionPayload(transition: "finished", reportId: reportId, generation: generation, reasonCode: nil), forKey: .transition)
        case .playbackFailed(let reportId, let generation, let reasonCode):
            try c.encode(PlaybackTransitionPayload(transition: "failed", reportId: reportId, generation: generation, reasonCode: reasonCode), forKey: .transition)
        case .dismissCapsule(let generation):
            try c.encodeIfPresent(generation, forKey: .generation)
        case .togglePause, .skipPlayback, .previewAnnouncementSample, .completeOnboarding, .deferOnboarding,
             .clearVisitedBulletins, .clearAllBulletins, .checkForUpdates, .downloadUpdate,
             .installUpdateAndRelaunch, .dismissUpdateError, .sendTestMobileBroadcast,
             .closeVoiceDrawer, .clearSearchFocus, .toggleMenuPanel:
            break
        }
    }

    private var intentTag: String {
        switch self {
        case .setPlatformEnabled: return "setPlatformEnabled"
        case .setPaused: return "setPaused"
        case .togglePause: return "togglePause"
        case .skipPlayback: return "skipPlayback"
        case .toggleQuiet: return "toggleQuiet"
        case .pinSpeaker: return "pinSpeaker"
        case .setSpeakerVoice: return "setSpeakerVoice"
        case .followPlatformVoice: return "followPlatformVoice"
        case .setSpeakerRate: return "setSpeakerRate"
        case .setSpeakerVolume: return "setSpeakerVolume"
        case .setSpeakerMuted: return "setSpeakerMuted"
        case .setCustomDeliveryCue: return "setCustomDeliveryCue"
        case .selectReadingShape: return "selectReadingShape"
        case .retryReport: return "retryReport"
        case .openWindow: return "openWindow"
        case .closeWindow: return "closeWindow"
        case .selectSettingsTab: return "selectSettingsTab"
        case .setLaunchAtLogin: return "setLaunchAtLogin"
        case .setShowTopCapsule: return "setShowTopCapsule"
        case .setShowMenuBar: return "setShowMenuBar"
        case .setAutomaticSpeech: return "setAutomaticSpeech"
        case .setQuietHours: return "setQuietHours"
        case .setAnnouncesTurnFinish: return "setAnnouncesTurnFinish"
        case .setPrefixMode: return "setPrefixMode"
        case .previewAnnouncementSample: return "previewAnnouncementSample"
        case .previewSpeaker: return "previewSpeaker"
        case .triggerVoiceProviderAction: return "triggerVoiceProviderAction"
        case .selectSummaryProvider: return "selectSummaryProvider"
        case .selectSummaryForm: return "selectSummaryForm"
        case .setGlobalPersona: return "setGlobalPersona"
        case .setSpeakerPersona: return "setSpeakerPersona"
        case .previewPersona: return "previewPersona"
        case .installPlatformHook: return "installPlatformHook"
        case .uninstallPlatformHook: return "uninstallPlatformHook"
        case .completeOnboarding: return "completeOnboarding"
        case .deferOnboarding: return "deferOnboarding"
        case .setBroadcastMode: return "setBroadcastMode"
        case .setBulletinSurface: return "setBulletinSurface"
        case .setBulletinCapacity: return "setBulletinCapacity"
        case .setBulletinAnchor: return "setBulletinAnchor"
        case .setBulletinStyle: return "setBulletinStyle"
        case .setDecisionTriageEnabled: return "setDecisionTriageEnabled"
        case .activateBulletinSlip: return "activateBulletinSlip"
        case .dismissBulletinSlip: return "dismissBulletinSlip"
        case .clearVisitedBulletins: return "clearVisitedBulletins"
        case .clearAllBulletins: return "clearAllBulletins"
        case .setBulletinOverflowExpanded: return "setBulletinOverflowExpanded"
        case .setNotchTrayExpanded: return "setNotchTrayExpanded"
        case .setAutoCheckUpdates: return "setAutoCheckUpdates"
        case .checkForUpdates: return "checkForUpdates"
        case .downloadUpdate: return "downloadUpdate"
        case .installUpdateAndRelaunch: return "installUpdateAndRelaunch"
        case .dismissUpdateError: return "dismissUpdateError"
        case .sendTestMobileBroadcast: return "sendTestMobileBroadcast"
        case .selectLineupPlatform: return "selectLineupPlatform"
        case .setLineupLifecycleFilter: return "setLineupLifecycleFilter"
        case .setLineupSearchQuery: return "setLineupSearchQuery"
        case .selectLineupSpeaker: return "selectLineupSpeaker"
        case .closeVoiceDrawer: return "closeVoiceDrawer"
        case .selectDrawerTab: return "selectDrawerTab"
        case .toggleDrawerComboField: return "toggleDrawerComboField"
        case .setDrawerVoiceSearch: return "setDrawerVoiceSearch"
        case .clearSearchFocus: return "clearSearchFocus"
        case .windowBecameKey: return "windowBecameKey"
        case .openSettingsTo: return "openSettingsTo"
        case .openLineupTo: return "openLineupTo"
        case .inspectSettingsPlatform: return "inspectSettingsPlatform"
        case .selectStatusFilter: return "selectStatusFilter"
        case .advanceOnboardingStep: return "advanceOnboardingStep"
        case .toggleMenuPanel: return "toggleMenuPanel"
        case .triggerShortcut: return "triggerShortcut"
        case .applicationReopen: return "applicationReopen"
        case .ingestReport: return "ingestReport"
        case .playbackStarted, .playbackFinished, .playbackFailed: return "playbackTransition"
        case .dismissCapsule: return "dismissCapsule"
        }
    }
}

public enum HostCredentialAction: Equatable, Sendable, Encodable {
    case saveVoiceKey(provider: VoiceProviderId, secret: String)
    case deleteVoiceKey(provider: VoiceProviderId)
    case saveSummaryKey(provider: SummaryProvider, secret: String)
    case deleteSummaryKey(provider: SummaryProvider)
    case refreshCredentials

    private enum CodingKeys: String, CodingKey {
        case action, provider, secret
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .saveVoiceKey(let provider, let secret):
            try c.encode("saveVoiceKey", forKey: .action)
            try c.encode(provider, forKey: .provider)
            try c.encode(secret, forKey: .secret)
        case .deleteVoiceKey(let provider):
            try c.encode("deleteVoiceKey", forKey: .action)
            try c.encode(provider, forKey: .provider)
        case .saveSummaryKey(let provider, let secret):
            try c.encode("saveSummaryKey", forKey: .action)
            try c.encode(provider, forKey: .provider)
            try c.encode(secret, forKey: .secret)
        case .deleteSummaryKey(let provider):
            try c.encode("deleteSummaryKey", forKey: .action)
            try c.encode(provider, forKey: .provider)
        case .refreshCredentials:
            try c.encode("refreshCredentials", forKey: .action)
        }
    }
}
