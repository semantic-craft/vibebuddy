import Foundation

public enum HostIntent: Equatable, Sendable {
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
    case retryReport(String)
    case openWindow(ShellWindowId)
    case closeWindow(ShellWindowId)
    case selectSettingsPanel(SettingsPanelId)
    case setLaunchAtLogin(Bool)
    case setShowTopCapsule(Bool)
    case setShowMenuBar(Bool)
    case setAutomaticSpeech(Bool)
    case setQuietHours(enabled: Bool, startHour: UInt8, endHour: UInt8)
    case setAnnouncesTurnStart(Bool)
    case setAnnouncesTurnFinish(Bool)
    case setPrefixMode(mode: PrefixMode, customPrefix: String)
    case setIntroducesSessions(Bool)
    case previewAnnouncementSample
    case triggerVoiceProviderAction(provider: VoiceProviderId, action: ProviderAction)
    case triggerSummaryAction(ProviderAction)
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

    case selectLineupPlatform(String?)
    case setLineupLifecycleFilter(LineupLifecycleFilter)
    case setLineupSearchQuery(String)
    case selectLineupSpeaker(SpeakerIdentity?)
    case closeVoiceDrawer
    case selectDrawerTab(DrawerTabId)
    case toggleDrawerComboField(DrawerComboField)
    case setDrawerVoiceSearch(String)
    case setCustomDeliveryCue(speaker: SpeakerIdentity, cue: String)
    case selectReadingShape(speaker: SpeakerIdentity, shape: SummaryForm)
    case selectSettingsTab(SettingsTabId)
    case inspectSettingsPlatform(String?)
    case selectStatusFilter(StatusFilterId)
    case advanceOnboardingStep(OnboardingStep)
    case toggleMenuPanel
    case triggerShortcut(ShellShortcut)
    case applicationReopen(hasVisibleWindows: Bool)
    case ingestReport(reportId: String, speaker: SpeakerIdentity, isOpening: Bool, bodyText: String, occurredAtSecs: Int64)
    case playbackStarted(reportId: String, generation: UInt64)
    case playbackFinished(reportId: String, generation: UInt64)
    case dismissCapsule(generation: UInt64? = nil)

    private static func speakerDict(_ s: SpeakerIdentity) -> [String: String] {
        ["source": s.source, "sessionId": s.sessionId]
    }
    private static func convDict(_ k: ConversationKey) -> [String: String] {
        ["platform": k.platform, "sessionKey": k.sessionKey]
    }
    private static func anchorDict(_ a: CornerAnchor) -> [String: Any] {
        switch a {
        case .preset(let corner): return ["kind": "preset", "corner": corner.rawValue]
        case .customNormalized(let x, let y, let down):
            return ["kind": "customNormalized", "xMilli": x, "yMilli": y, "growDownward": down]
        }
    }

    public func jsonObject() -> [String: Any] {
        switch self {
        case .setPlatformEnabled(let id, let e):
            return ["intent": "setPlatformEnabled", "platform_id": id, "enabled": e]
        case .setPaused(let p):
            return ["intent": "setPaused", "paused": p]
        case .togglePause:
            return ["intent": "togglePause"]
        case .skipPlayback:
            return ["intent": "skipPlayback"]
        case .toggleQuiet(let e):
            return ["intent": "toggleQuiet", "enabled": e]
        case .pinSpeaker(let s, let p):
            return ["intent": "pinSpeaker", "speaker": Self.speakerDict(s), "pinned": p]
        case .setSpeakerVoice(let s, let v):
            return ["intent": "setSpeakerVoice", "speaker": Self.speakerDict(s), "voice_id": v]
        case .followPlatformVoice(let s):
            return ["intent": "followPlatformVoice", "speaker": Self.speakerDict(s)]
        case .setSpeakerRate(let s, let r):
            return ["intent": "setSpeakerRate", "speaker": Self.speakerDict(s), "rate_milli": r]
        case .setSpeakerVolume(let s, let v):
            return ["intent": "setSpeakerVolume", "speaker": Self.speakerDict(s), "volume_milli": v]
        case .setSpeakerMuted(let s, let m):
            return ["intent": "setSpeakerMuted", "speaker": Self.speakerDict(s), "muted": m]
        case .retryReport(let id):
            return ["intent": "retryReport", "report_id": id]
        case .openWindow(let w):
            return ["intent": "openWindow", "window": w.rawValue]
        case .closeWindow(let w):
            return ["intent": "closeWindow", "window": w.rawValue]
        case .selectSettingsPanel(let p):
            return ["intent": "selectSettingsPanel", "panel": p.rawValue]
        case .setLaunchAtLogin(let e):
            return ["intent": "setLaunchAtLogin", "enabled": e]
        case .setShowTopCapsule(let e):
            return ["intent": "setShowTopCapsule", "enabled": e]
        case .setShowMenuBar(let s):
            return ["intent": "setShowMenuBar", "show": s]
        case .setAutomaticSpeech(let e):
            return ["intent": "setAutomaticSpeech", "enabled": e]
        case .setQuietHours(let e, let start, let end):
            return ["intent": "setQuietHours", "enabled": e, "start_hour": start, "end_hour": end]
        case .setAnnouncesTurnStart(let e):
            return ["intent": "setAnnouncesTurnStart", "enabled": e]
        case .setAnnouncesTurnFinish(let e):
            return ["intent": "setAnnouncesTurnFinish", "enabled": e]
        case .setPrefixMode(let m, let prefix):
            return ["intent": "setPrefixMode", "mode": m.rawValue, "custom_prefix": prefix]
        case .setIntroducesSessions(let e):
            return ["intent": "setIntroducesSessions", "enabled": e]
        case .previewAnnouncementSample:
            return ["intent": "previewAnnouncementSample"]
        case .triggerVoiceProviderAction(let prov, let act):
            return ["intent": "triggerVoiceProviderAction", "provider": prov.rawValue, "action": act.rawValue]
        case .triggerSummaryAction(let act):
            return ["intent": "triggerSummaryAction", "action": act.rawValue]
        case .selectSummaryProvider(let prov):
            return ["intent": "selectSummaryProvider", "provider": prov.rawValue]
        case .selectSummaryForm(let form):
            return ["intent": "selectSummaryForm", "form": form.rawValue]
        case .setGlobalPersona(let id):
            return ["intent": "setGlobalPersona", "persona_id": id ?? NSNull()]
        case .setSpeakerPersona(let speaker, let id):
            return ["intent": "setSpeakerPersona", "speaker": Self.speakerDict(speaker), "persona_id": id ?? NSNull()]
        case .previewPersona(let id):
            return ["intent": "previewPersona", "persona_id": id]
        case .installPlatformHook(let id):
            return ["intent": "installPlatformHook", "platform_id": id]
        case .uninstallPlatformHook(let id):
            return ["intent": "uninstallPlatformHook", "platform_id": id]
        case .completeOnboarding:
            return ["intent": "completeOnboarding"]
        case .deferOnboarding:
            return ["intent": "deferOnboarding"]
        case .setBroadcastMode(let m):
            return ["intent": "setBroadcastMode", "mode": m.rawValue]
        case .setBulletinSurface(let s):
            return ["intent": "setBulletinSurface", "surface": s.rawValue]
        case .setBulletinCapacity(let c):
            return ["intent": "setBulletinCapacity", "capacity": c.rawValue]
        case .setBulletinAnchor(let a):
            return ["intent": "setBulletinAnchor", "anchor": Self.anchorDict(a)]
        case .setBulletinStyle(let prompt):
            return ["intent": "setBulletinStyle", "prompt": prompt]
        case .setDecisionTriageEnabled(let enabled):
            return ["intent": "setDecisionTriageEnabled", "enabled": enabled]
        case .activateBulletinSlip(let k):
            return ["intent": "activateBulletinSlip", "conversation_key": Self.convDict(k)]
        case .dismissBulletinSlip(let k):
            return ["intent": "dismissBulletinSlip", "conversation_key": Self.convDict(k)]
        case .clearVisitedBulletins:
            return ["intent": "clearVisitedBulletins"]
        case .clearAllBulletins:
            return ["intent": "clearAllBulletins"]
        case .setBulletinOverflowExpanded(let e):
            return ["intent": "setBulletinOverflowExpanded", "expanded": e]
        case .setNotchTrayExpanded(let e):
            return ["intent": "setNotchTrayExpanded", "expanded": e]
        case .selectLineupPlatform(let id):
            return ["intent": "selectLineupPlatform", "platformId": id ?? NSNull()]
        case .setLineupLifecycleFilter(let f):
            return ["intent": "setLineupLifecycleFilter", "filter": f.rawValue]
        case .setLineupSearchQuery(let q):
            return ["intent": "setLineupSearchQuery", "query": q]
        case .selectLineupSpeaker(let s):
            return ["intent": "selectLineupSpeaker", "speaker": s.map(Self.speakerDict) ?? NSNull()]
        case .closeVoiceDrawer:
            return ["intent": "closeVoiceDrawer"]
        case .selectDrawerTab(let t):
            return ["intent": "selectDrawerTab", "tab": t.rawValue]
        case .toggleDrawerComboField(let f):
            return ["intent": "toggleDrawerComboField", "field": f.rawValue]
        case .setDrawerVoiceSearch(let q):
            return ["intent": "setDrawerVoiceSearch", "query": q]
        case .setCustomDeliveryCue(let s, let cue):
            return ["intent": "setCustomDeliveryCue", "speaker": Self.speakerDict(s), "cue": cue]
        case .selectReadingShape(let s, let shape):
            return ["intent": "selectReadingShape", "speaker": Self.speakerDict(s), "shape": shape.rawValue]
        case .selectSettingsTab(let t):
            return ["intent": "selectSettingsTab", "tab": t.rawValue]
        case .setAutoCheckUpdates(let e):
            return ["intent": "setAutoCheckUpdates", "enabled": e]
        case .checkForUpdates:
            return ["intent": "checkForUpdates"]
        case .downloadUpdate:
            return ["intent": "downloadUpdate"]
        case .installUpdateAndRelaunch:
            return ["intent": "installUpdateAndRelaunch"]
        case .dismissUpdateError:
            return ["intent": "dismissUpdateError"]
        case .inspectSettingsPlatform(let id):
            return ["intent": "inspectSettingsPlatform", "platformId": id ?? NSNull()]
        case .selectStatusFilter(let f):
            return ["intent": "selectStatusFilter", "filter": f.rawValue]
        case .advanceOnboardingStep(let st):
            return ["intent": "advanceOnboardingStep", "step": st.rawValue]
        case .toggleMenuPanel:
            return ["intent": "toggleMenuPanel"]
        case .triggerShortcut(let sc):
            return ["intent": "triggerShortcut", "shortcut": sc.rawValue]
        case .applicationReopen(let vis):
            return ["intent": "applicationReopen", "hasVisibleWindows": vis]
        case .ingestReport(let id, let spk, let open, let text, let ts):
            return [
                "intent": "ingestReport",
                "event": [
                    "reportId": id, "agent": Self.speakerDict(spk),
                    "isOpening": open, "bodyText": text, "occurredAtSecs": ts, "receivedAtSecs": ts, "sourceTimeUnknown": false,
                ],
            ]
        case .playbackStarted(let id, let gen):
            return ["intent": "playbackTransition", "transition": ["transition": "started", "report_id": id, "generation": gen]]
        case .playbackFinished(let id, let gen):
            return ["intent": "playbackTransition", "transition": ["transition": "finished", "report_id": id, "generation": gen]]
        case .dismissCapsule(let gen):
            if let gen {
                return ["intent": "dismissCapsule", "generation": gen]
            }
            return ["intent": "dismissCapsule"]
        }
    }
}

public enum HostCredentialAction: Equatable, Sendable {
    case saveVoiceKey(provider: VoiceProviderId, secret: String)
    case deleteVoiceKey(provider: VoiceProviderId)
    case saveSummaryKey(provider: SummaryProvider, secret: String)
    case deleteSummaryKey(provider: SummaryProvider)
    case refreshCredentials

    public func jsonObject() -> [String: Any] {
        switch self {
        case .saveVoiceKey(let p, let s): return ["action": "saveVoiceKey", "provider": p.rawValue, "secret": s]
        case .deleteVoiceKey(let p): return ["action": "deleteVoiceKey", "provider": p.rawValue]
        case .saveSummaryKey(let p, let s): return ["action": "saveSummaryKey", "provider": p.rawValue, "secret": s]
        case .deleteSummaryKey(let p): return ["action": "deleteSummaryKey", "provider": p.rawValue]
        case .refreshCredentials: return ["action": "refreshCredentials"]
        }
    }
}
