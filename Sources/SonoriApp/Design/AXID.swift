/// Stable UI identifiers. Scene IDs remain separate from accessibility identifiers.
enum AXID {
    static let menuIcon = "sonori.menu.icon"
    static func settings(_ element: String) -> String { "sonori.settings.\(element)" }
    static func persona(_ element: String) -> String { "sonori.persona.\(element)" }
    static func editor(_ element: String) -> String { "sonori.editor.\(element)" }
    static func preview(_ element: String) -> String { "sonori.preview.\(element)" }

    static let lineupActions = "sonori.lineup.actions"
    static func lineup(_ element: String) -> String { "sonori.lineup.\(element)" }
    static func lineupRow(_ id: String) -> String { "sonori.lineup.row.\(id)" }
    static func lineupPlatform(_ id: String) -> String { "sonori.lineup.platform.\(id)" }
    static func lineupGroup(_ id: String) -> String { "sonori.lineup.group.\(id)" }
    static func lineupPlatformSection(_ id: String) -> String { "sonori.lineup.section.\(id)" }
    static func lineupVoice(_ id: String) -> String { "sonori.lineup.voice.\(id)" }
    static func lineupPreset(_ id: String) -> String { "sonori.lineup.preset.\(id)" }
    static func child(_ parent: String, _ element: String) -> String { "\(parent).\(element)" }

    static let menuLineup = "sonori.menu.lineup"
    static let menuSettings = "sonori.menu.settings"
    static let previewHeading = "sonori.preview.heading"
    static let settingsWindow = "sonori.settings.window"
    static let panelPause = "sonori.menu.pause"
    static let panelPhase = "sonori.menu.phase"
    static let menuClearPending = "sonori.menu.clearPending"
    static let confirmDestructive = "sonori.confirm.destructive"
    static let confirmCancel = "sonori.confirm.cancel"
    static let panelSkip = "sonori.menu.skip"
    static let panelQuiet = "sonori.menu.quiet"
    static let panelQuit = "sonori.menu.quit"
    static let autoReceiveToggle = "sonori.autoReceive.toggle"
    static let sourceSettings = "sonori.sources.settings"
    static let summaryConnect = "sonori.summary.connect"
    static let summaryStatus = "sonori.summary.status"
    static let summaryMore = "sonori.summary.more"
    static let summaryProvider = "sonori.summary.provider"
    static let summaryResult = "sonori.summary.result"
    static let voiceConnectionResult = "sonori.voice.connectionResult"
    static let onboardingNextVoice = "sonori.onboarding.nextVoice"
    static let onboardingSourcePath = "sonori.onboarding.sourcePath"
    static let onboardingNoSources = "sonori.onboarding.noSources"
    static let onboardingDeferSources = "sonori.onboarding.deferSources"
    static let onboardingPreviewVoice = "sonori.onboarding.previewVoice"
    static let onboardingWaitReport = "sonori.onboarding.waitReport"
    static let onboardingFinish = "sonori.onboarding.finish"
    static let onboardingLater = "sonori.onboarding.later"
    static let loginItemToggle = "sonori.settings.itemToggle"
    static let openOnboarding = "sonori.settings.onboarding"
    static let previewReport = "sonori.preview.report"
    static let previewPause = "sonori.preview.pause"
    static let previewSkip = "sonori.preview.skip"
    static let previewEmpty = "sonori.preview.empty"
    static let previewConnect = "sonori.preview.connect"
    static let previewRetry = "sonori.preview.retry"
    static let capsuleClose = "sonori.capsule.close"
    static let menuEmpty = "sonori.menu.empty"
    static let menuRecent = "sonori.menu.recent"
    static let menuConnect = "sonori.menu.connect"
    static let menuPending = "sonori.menu.pending"
    static let menuPersonas = "sonori.menu.personas"
    static let menuPersonaManage = "sonori.menu.personaManage"
    static let menuNowPlayingText = "sonori.menu.nowPlayingText"
    static let panelMute = "sonori.menu.mute"
    static let menuRetry = "sonori.menu.retry"
    static func sourceToggle(_ id: String) -> String { "sonori.sources.toggle.\(id)" }
    static func sourceDetail(_ id: String) -> String { "sonori.settings.platform.\(id)" }
    static func report(_ id: String) -> String { "sonori.menu.report.\(id)" }
    static func voiceConnect(_ id: String) -> String { "sonori.voice.connect.\(id)" }
    static func voiceStatus(_ id: String) -> String { "sonori.voice.status.\(id)" }
    static func voiceMore(_ id: String) -> String { "sonori.voice.more.\(id)" }
}
