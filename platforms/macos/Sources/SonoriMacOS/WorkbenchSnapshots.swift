import Foundation

public struct LaunchPolicySnapshot: Codable, Equatable, Sendable {
    public let versionJsonOnly: Bool
    public let uiSmokeTest: Bool
    public let isPreview: Bool
    public let isIsolated: Bool
    public let holdDurationSeconds: UInt64?
    public let shouldRunResidentLoop: Bool
}

public struct PersonaChipSnapshot: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let title: String
    public let subtitle: String
    public let isSelected: Bool
    public let axId: String
}

public struct StyleGroupSnapshot: Codable, Equatable, Identifiable, Sendable {
    public let category: StyleCategory
    public let title: String
    public let subtitle: String
    public let items: [PersonaChipSnapshot]
    public var id: String { category.rawValue }
}

public struct MenuBarSnapshot: Codable, Equatable, Sendable {
    public let bellState: SuzuBellState
    public let statusHeadline: String
    public let pendingQueueCount: Int
    public let pendingBadgeText: String
    public let isPanelOpen: Bool
    public let showMenuBar: Bool
    public let manualDnd: Bool
    public let quietMode: QuietMode
    public let broadcastMode: BroadcastMode
    public let unreadBulletinCount: Int
    public let globalPersonaId: String?
    public internal(set) var personaChips: [PersonaChipSnapshot]?
    public let updatePill: MenuBarUpdatePillSnapshot?
    public let axMenuIcon: String
    public let axMenuPhase: String
}

public struct NowPlayingSnapshot: Codable, Equatable, Sendable {
    public let phase: PlaybackPhase
    public let isSpeaking: Bool
    public let isPaused: Bool
    public let activeReportId: String?
    public let speaker: SpeakerIdentity?
    public let speakerTitle: String
    public let voiceSummary: String
    public let bodyText: String
    public let canPauseOrResume: Bool
    public let canSkip: Bool
    public let axPauseId: String
    public let axSkipId: String
    public let axQuietId: String
}

public struct RecentDeliverySnapshot: Codable, Equatable, Identifiable, Sendable {
    public let reportId: String
    public let speaker: SpeakerIdentity
    public let platformId: String
    public let platformName: String
    public let speakerLabel: String
    public let bodyExcerpt: String
    public let isOpening: Bool
    public let occurredAtSecs: Int64
    public let playbackState: ReportPlaybackState
    public var id: String { reportId }
}

public struct CapsulePanelState: Codable, Equatable, Sendable {
    public let isVisible: Bool
    public let speakerTitle: String
    public let text: String
    public let sourcePlatform: String?
    public let dismissalGeneration: UInt64
    public let shownAtSecs: Int64?

    public init(
        isVisible: Bool = false,
        speakerTitle: String = "",
        text: String = "",
        sourcePlatform: String? = nil,
        dismissalGeneration: UInt64 = 0,
        shownAtSecs: Int64? = nil
    ) {
        self.isVisible = isVisible
        self.speakerTitle = speakerTitle
        self.text = text
        self.sourcePlatform = sourcePlatform
        self.dismissalGeneration = dismissalGeneration
        self.shownAtSecs = shownAtSecs
    }
}

public struct WorkbenchSnapshot: Codable, Equatable, Sendable {
    public internal(set) var apiVersion: UInt32
    public internal(set) var revision: UInt64
    public internal(set) var activationPolicy: ActivationPolicy
    public internal(set) var visibleWindows: [ShellWindowId]
    public internal(set) var keyWindow: ShellWindowId?
    public internal(set) var menuBar: MenuBarSnapshot
    public internal(set) var nowPlaying: NowPlayingSnapshot
    public internal(set) var recentDeliveries: [RecentDeliverySnapshot]
    public internal(set) var capsule: CapsulePanelState
    public internal(set) var bulletin: BulletinOverlaySnapshot
    public internal(set) var lineupWall: LineupWallSnapshot
    public internal(set) var voiceDrawer: VoiceDrawerSnapshot
    public internal(set) var settings: ShellSettingsSnapshot
    public internal(set) var onboarding: OnboardingSnapshot
    public internal(set) var launchPolicy: LaunchPolicySnapshot
    public internal(set) var relaunchRequested: Bool?
}
