import Foundation

public enum ActivationPolicy: String, Codable, Equatable, Sendable { case regular, accessory }

public enum ShellWindowId: String, Codable, CaseIterable, Hashable, Sendable {
    case lineup, settings, onboarding, menuPanelPreview
    public var isShellWindow: Bool { self != .menuPanelPreview }
    public var axIdentifier: String { self == .settings ? "settingsWindow" : rawValue }
    public var allowsZoom: Bool { self != .settings }
    public var defaultContentSize: CGSize {
        switch self {
        case .lineup: return CalmNativeTheme.Size.lineupWindow
        case .settings: return CalmNativeTheme.Size.settingsWindow
        case .onboarding: return CalmNativeTheme.Size.onboardingWindow
        case .menuPanelPreview: return CalmNativeTheme.Size.menuPanelPreview
        }
    }
    public var defaultWindowTitle: String {
        switch self {
        case .lineup: return "阵容"
        case .settings: return "通用"
        case .onboarding: return "开始使用 Sonori"
        case .menuPanelPreview: return "Sonori"
        }
    }
}

public enum SuzuBellState: String, Codable, CaseIterable, Equatable, Sendable {
    case quiet, speaking, pending, paused, doNotDisturb, silentBulletin
}

public enum BroadcastMode: String, Codable, CaseIterable, Equatable, Sendable {
    case voice, silentBulletin, voiceAndBulletin
    public var title: String {
        switch self {
        case .voice: return "语音"
        case .silentBulletin: return "静音简报"
        case .voiceAndBulletin: return "语音+简报"
        }
    }
}

public enum BulletinSurface: String, Codable, CaseIterable, Equatable, Sendable {
    case notchBadge, cornerStack
    public var title: String { self == .notchBadge ? "灵动岛微章" : "屏幕角落便签栈" }
}

public enum BulletinCapacity: String, Codable, CaseIterable, Equatable, Sendable {
    case three, four
    public var title: String { self == .three ? "3 张" : "4 张" }
}

public enum ScreenCorner: String, Codable, CaseIterable, Equatable, Sendable {
    case topRight, bottomRight, bottomLeft, topLeft
    public var title: String {
        switch self {
        case .topRight: return "右上"
        case .bottomRight: return "右下"
        case .bottomLeft: return "左下"
        case .topLeft: return "左上"
        }
    }
    public var growsDownward: Bool { self == .topRight || self == .topLeft }
}

public enum CornerAnchor: Codable, Equatable, Sendable {
    case preset(corner: ScreenCorner)
    case customNormalized(xMilli: UInt16, yMilli: UInt16, growDownward: Bool)
    private enum CodingKeys: String, CodingKey { case kind, corner, xMilli, yMilli, growDownward }
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .kind) {
        case "preset": self = .preset(corner: try c.decode(ScreenCorner.self, forKey: .corner))
        case "customNormalized":
            self = .customNormalized(
                xMilli: try c.decode(UInt16.self, forKey: .xMilli),
                yMilli: try c.decode(UInt16.self, forKey: .yMilli),
                growDownward: try c.decode(Bool.self, forKey: .growDownward)
            )
        case let other: throw DecodingError.dataCorruptedError(forKey: .kind, in: c, debugDescription: other)
        }
    }
    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .preset(let corner):
            try c.encode("preset", forKey: .kind); try c.encode(corner, forKey: .corner)
        case .customNormalized(let x, let y, let down):
            try c.encode("customNormalized", forKey: .kind)
            try c.encode(x, forKey: .xMilli); try c.encode(y, forKey: .yMilli); try c.encode(down, forKey: .growDownward)
        }
    }
}

public enum BulletinStylePreset: String, Codable, CaseIterable, Equatable, Sendable {
    case wire, actionBrief, warmDesk, custom
}
public enum BulletinStage: String, Codable, Equatable, Sendable { case instant, refined }
public enum SlipReadState: String, Codable, Equatable, Sendable { case unread, visited }
public enum JumpFailureReason: String, Codable, Equatable, Sendable {
    case sessionClosed, appNotRunning, accessibilityUnavailable
}
public struct ConversationKey: Codable, Hashable, Sendable {
    public let platform: String; public let sessionKey: String
    public init(platform: String, sessionKey: String) { self.platform = platform; self.sessionKey = sessionKey }
}

public struct SpeakerIdentity: Codable, Hashable, Sendable {
    public let source: String
    public let sessionId: String
    public init(source: String, sessionId: String) { self.source = source; self.sessionId = sessionId }
    public static func platformSpeaker(_ source: String) -> SpeakerIdentity {
        SpeakerIdentity(source: source, sessionId: "__platform__")
    }
    public var isPlatformSpeaker: Bool { sessionId == "__platform__" }
}

public enum QuietMode: Codable, Equatable, Sendable {
    case off, manual, timed(untilSecs: Int64)
    private enum CodingKeys: String, CodingKey { case mode, untilSecs }
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .mode) {
        case "off": self = .off
        case "manual": self = .manual
        case "timed": self = .timed(untilSecs: try c.decode(Int64.self, forKey: .untilSecs))
        case let other: throw DecodingError.dataCorruptedError(forKey: .mode, in: c, debugDescription: other)
        }
    }
    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .off: try c.encode("off", forKey: .mode)
        case .manual: try c.encode("manual", forKey: .mode)
        case .timed(let untilSecs):
            try c.encode("timed", forKey: .mode); try c.encode(untilSecs, forKey: .untilSecs)
        }
    }
}

public enum PlaybackPhase: Codable, Equatable, Sendable {
    case idle
    case preparing(reportId: String, generation: UInt64)
    case speaking(reportId: String, generation: UInt64)
    case paused(pendingCount: Int)
    case failed(reportId: String, reasonCode: String)

    private enum OuterKeys: String, CodingKey { case preparing, speaking, paused, failed }
    private struct ReportGen: Codable { let report_id: String; let generation: UInt64 }
    private struct PausedBody: Codable { let pending_count: Int }
    private struct FailedBody: Codable { let report_id: String; let reason_code: String }

    public init(from decoder: Decoder) throws {
        if let single = try? decoder.singleValueContainer(),
           let str = try? single.decode(String.self), str == "idle" { self = .idle; return }
        let c = try decoder.container(keyedBy: OuterKeys.self)
        if let v = try c.decodeIfPresent(ReportGen.self, forKey: .preparing) {
            self = .preparing(reportId: v.report_id, generation: v.generation)
        } else if let v = try c.decodeIfPresent(ReportGen.self, forKey: .speaking) {
            self = .speaking(reportId: v.report_id, generation: v.generation)
        } else if let v = try c.decodeIfPresent(PausedBody.self, forKey: .paused) {
            self = .paused(pendingCount: v.pending_count)
        } else if let v = try c.decodeIfPresent(FailedBody.self, forKey: .failed) {
            self = .failed(reportId: v.report_id, reasonCode: v.reason_code)
        } else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "PlaybackPhase"))
        }
    }

    public func encode(to encoder: Encoder) throws {
        switch self {
        case .idle: var s = encoder.singleValueContainer(); try s.encode("idle")
        case .preparing(let id, let g): var c = encoder.container(keyedBy: OuterKeys.self); try c.encode(ReportGen(report_id: id, generation: g), forKey: .preparing)
        case .speaking(let id, let g): var c = encoder.container(keyedBy: OuterKeys.self); try c.encode(ReportGen(report_id: id, generation: g), forKey: .speaking)
        case .paused(let n): var c = encoder.container(keyedBy: OuterKeys.self); try c.encode(PausedBody(pending_count: n), forKey: .paused)
        case .failed(let id, let r): var c = encoder.container(keyedBy: OuterKeys.self); try c.encode(FailedBody(report_id: id, reason_code: r), forKey: .failed)
        }
    }
}

public enum ReportPlaybackState: String, Codable, CaseIterable, Equatable, Sendable { case queued, playing, played, skipped, failed }
public enum OverriddenField: String, Codable, CaseIterable, Equatable, Sendable { case voice, persona, delivery, readingMode, promptRule }
public enum LineupLifecycleFilter: String, Codable, CaseIterable, Equatable, Sendable { case active, inactive }
public enum DrawerTabId: String, Codable, CaseIterable, Equatable, Sendable {
    case voice, announce, sessions, advanced
    public var title: String {
        switch self {
        case .voice: return "声音"
        case .announce: return "播报"
        case .sessions: return "对话"
        case .advanced: return "高级"
        }
    }
}
public enum DrawerComboField: String, Codable, CaseIterable, Equatable, Sendable { case voice, persona, delivery, shape }
public enum VoiceProviderId: String, Codable, CaseIterable, Equatable, Sendable { case grok, qwen, openai, doubao, minimax, gemini, mimo, deepseek, edgeTTS }
public enum QuickPresetId: String, Codable, CaseIterable, Equatable, Sendable { case serious, sajiao, coquettish, sultry, huola, shapeAction = "shape.action" }
public enum SummaryForm: String, Codable, CaseIterable, Equatable, Sendable {
    case short, standard, detailed
    public var title: String {
        switch self {
        case .short: return "简短"
        case .standard: return "标准"
        case .detailed: return "详细"
        }
    }
}
public enum SettingsTabId: String, Codable, CaseIterable, Equatable, Sendable { case general, platforms, voices, personas, announce, status }
public enum SettingsPanelId: String, Codable, CaseIterable, Equatable, Sendable { case general, voices, personas, sources }
public enum ShellShortcut: String, Codable, CaseIterable, Equatable, Sendable { case search, lineupToggle, settingsOpen, playbackTogglePause, playbackSkip, playbackQuiet }
public enum SpeakerPolicy: String, Codable, CaseIterable, Equatable, Sendable { case platform, project }
public enum ProviderAction: String, Codable, CaseIterable, Equatable, Sendable { case connect, test, retest, retryRead }
public enum SummaryProvider: String, Codable, CaseIterable, Equatable, Sendable {
    case gemini, qwen, openai, deepseek
    public var title: String {
        switch self {
        case .gemini: return "Gemini"
        case .qwen: return "Qwen"
        case .openai: return "OpenAI"
        case .deepseek: return "DeepSeek"
        }
    }
}
public enum PrefixMode: String, Codable, CaseIterable, Equatable, Sendable {
    case speakerName, platformProject, custom
    public var title: String {
        switch self {
        case .speakerName: return "说话者名称"
        case .platformProject: return "平台 + 项目"
        case .custom: return "自定义前缀"
        }
    }
}
public enum StatusFilterId: String, Codable, CaseIterable, Equatable, Sendable {
    case all, inconsistent, overLimit, unknown
    public var title: String {
        switch self {
        case .all: return "全部"
        case .inconsistent: return "不一致"
        case .overLimit: return "超限"
        case .unknown: return "未知"
        }
    }
}
public enum OnboardingStep: String, Codable, CaseIterable, Equatable, Sendable {
    case sources, voice, report
    public var title: String {
        switch self {
        case .sources: return "1. 连接来源"
        case .voice: return "2. 选择声音"
        case .report: return "3. 接收首条回报"
        }
    }
}
public enum OnboardingHookState: String, Codable, CaseIterable, Equatable, Sendable { case listener, missing, installed, pluginReceived }

public struct PersonaChipSnapshot: Codable, Equatable, Identifiable, Sendable {
    public let id: String; public let title: String; public let subtitle: String; public let isSelected: Bool; public let axId: String
}
public struct MenuBarSnapshot: Codable, Equatable, Sendable {
    public let bellState: SuzuBellState; public let statusHeadline: String; public let pendingQueueCount: Int
    public let pendingBadgeText: String; public let isPanelOpen: Bool; public let showMenuBar: Bool
    public let manualDnd: Bool; public let quietMode: QuietMode
    public let broadcastMode: BroadcastMode; public let unreadBulletinCount: Int
    public let globalPersonaId: String?
    public let personaChips: [PersonaChipSnapshot]; public let axMenuIcon: String; public let axMenuPhase: String
}
public struct NowPlayingSnapshot: Codable, Equatable, Sendable {
    public let phase: PlaybackPhase; public let isSpeaking: Bool; public let isPaused: Bool
    public let activeReportId: String?; public let speaker: SpeakerIdentity?; public let speakerTitle: String
    public let voiceSummary: String; public let bodyText: String; public let canPauseOrResume: Bool
    public let canSkip: Bool; public let axPauseId: String; public let axSkipId: String; public let axQuietId: String
}
public struct RecentDeliverySnapshot: Codable, Equatable, Identifiable, Sendable {
    public let reportId: String; public let speaker: SpeakerIdentity; public let platformId: String
    public let platformName: String; public let speakerLabel: String; public let bodyExcerpt: String
    public let isOpening: Bool; public let occurredAtSecs: Int64; public let playbackState: ReportPlaybackState
    public var id: String { reportId }
}
public struct CapsulePanelState: Codable, Equatable, Sendable {
    public let isVisible: Bool; public let speakerTitle: String; public let text: String
    public let sourcePlatform: String?; public let dismissalGeneration: UInt64; public let shownAtSecs: Int64?
    public init(isVisible: Bool = false, speakerTitle: String = "", text: String = "", sourcePlatform: String? = nil, dismissalGeneration: UInt64 = 0, shownAtSecs: Int64? = nil) {
        self.isVisible = isVisible; self.speakerTitle = speakerTitle; self.text = text
        self.sourcePlatform = sourcePlatform; self.dismissalGeneration = dismissalGeneration; self.shownAtSecs = shownAtSecs
    }
}
public struct BrandTileSpec: Codable, Equatable, Sendable {
    public let id: String; public let label: String; public let hexColor: String; public let iconKind: String; public let iconToken: String
    public init(id: String, label: String, hexColor: String, iconKind: String, iconToken: String) {
        self.id = id; self.label = label; self.hexColor = hexColor; self.iconKind = iconKind; self.iconToken = iconToken
    }
}
public struct PlatformLinkState: Codable, Equatable, Sendable { public let state: String; public let count: Int? }
public struct VoiceSourcePayload: Codable, Equatable, Sendable { public let kind: String; public let speaker: SpeakerIdentity? }
public struct VoiceResolution: Codable, Equatable, Sendable {
    public let speaker: SpeakerIdentity; public let voiceId: String; public let source: VoiceSourcePayload
}
public struct LineupPlatformRowSnapshot: Codable, Equatable, Identifiable, Sendable {
    public let id: String; public let name: String; public let brandTile: BrandTileSpec; public let enabled: Bool
    public let awaitsOptIn: Bool; public let link: PlatformLinkState; public let linkLabel: String
    public let speakerCount: Int; public let defaultVoiceId: String; public let isSelected: Bool
}
public struct LineupSpeakerCardSnapshot: Codable, Equatable, Sendable {
    public let identity: SpeakerIdentity; public let resolvedSpeaker: SpeakerIdentity; public let displayName: String
    public let scopeBadge: String; public let brandTile: BrandTileSpec; public let voiceResolution: VoiceResolution
    public let voiceChipLabel: String; public let providerTile: BrandTileSpec; public let isPinned: Bool
    public let isMuted: Bool; public let overridesDefaults: Bool; public let overriddenFields: [OverriddenField]
    public let rateMilli: UInt16; public let volumeMilli: UInt16; public let lastReportExcerpt: String?
    public let lastOccurredAtSecs: Int64?; public let isSelected: Bool
}
public struct LineupWallSnapshot: Codable, Equatable, Sendable {
    public let windowTitle: String; public let subtitle: String; public let selectedPlatformId: String?
    public let lifecycleFilter: LineupLifecycleFilter; public let searchQuery: String; public let isSearchFocused: Bool
    public let activeSpeakerCount: Int; public let inactiveSpeakerCount: Int; public let mutedSpeakerCount: Int
    public let pendingQueueCount: Int; public let platforms: [LineupPlatformRowSnapshot]
    public let speakers: [LineupSpeakerCardSnapshot]; public let selectedSpeaker: SpeakerIdentity?
}
public struct ComboRowSnapshot: Codable, Equatable, Sendable {
    public let field: DrawerComboField; public let title: String; public let summaryLabel: String
    public let sourceBadge: String; public let isOverridden: Bool; public let isExpanded: Bool
    public let axRowId: String; public let axToggleId: String
}
public struct VoiceCatalogItemSnapshot: Codable, Equatable, Sendable {
    public let voiceId: String; public let displayName: String; public let provider: VoiceProviderId?
    public let providerTile: BrandTileSpec; public let language: String; public let isSelected: Bool
}
public struct VoicePickerSnapshot: Codable, Equatable, Sendable {
    public let searchQuery: String; public let currentVoiceId: String; public let canResetToInherited: Bool
    public let items: [VoiceCatalogItemSnapshot]
}
public struct QuickPresetCardSnapshot: Codable, Equatable, Sendable {
    public let id: QuickPresetId; public let slug: String; public let title: String; public let subtitle: String; public let axId: String
}
public struct ComboSampleSnapshot: Codable, Equatable, Sendable {
    public let sampleText: String; public let charCount: Int; public let synthesisInstruction: String; public let axPreviewId: String
}
public struct VoiceDrawerSnapshot: Codable, Equatable, Sendable {
    public let isOpen: Bool; public let targetSpeaker: SpeakerIdentity?; public let targetBrandTile: BrandTileSpec
    public let speakerTitle: String
    public let scopeCaption: String; public let activeTab: DrawerTabId; public let tabs: [DrawerTabId]
    public let expandedComboField: DrawerComboField?; public let comboRows: [ComboRowSnapshot]
    public let voicePicker: VoicePickerSnapshot; public let personaOptions: [PersonaChipSnapshot]
    public let deliveryCue: String; public let readingShape: SummaryForm; public let rateMilli: UInt16
    public let volumeMilli: UInt16; public let isMuted: Bool; public let quickPresets: [QuickPresetCardSnapshot]
    public let sample: ComboSampleSnapshot
}
public struct ProviderConnectionState: Codable, Equatable, Sendable {
    public let state: String; public let envManaged: Bool?; public let reason: String?
}
public struct SettingsSidebarItemSnapshot: Codable, Equatable, Sendable {
    public let id: SettingsTabId; public let title: String; public let sfSymbol: String; public let isSelected: Bool
}
public struct GeneralSettingsSnapshot: Codable, Equatable, Sendable {
    public let automaticSpeech: Bool; public let showTopCapsule: Bool; public let launchAtLogin: Bool; public let showMenuBar: Bool
}
public struct PlatformDetailSettingSnapshot: Codable, Equatable, Sendable {
    public let id: String; public let name: String; public let brandTile: BrandTileSpec; public let enabled: Bool
    public let requiresOptIn: Bool; public let awaitsOptIn: Bool; public let speakerPolicy: SpeakerPolicy
    public let defaultVoiceId: String; public let link: PlatformLinkState; public let linkLabel: String; public let isInspected: Bool
}
public struct PlatformsSettingsSnapshot: Codable, Equatable, Sendable {
    public let inspectedPlatformId: String?; public let items: [PlatformDetailSettingSnapshot]
}
public struct ProviderRowSnapshot: Codable, Equatable, Sendable {
    public let provider: VoiceProviderId; public let slug: String; public let brandTile: BrandTileSpec
    public let requiresApiKey: Bool; public let connectionState: ProviderConnectionState; public let statusText: String
    public let primaryAction: ProviderAction?; public let hasStoredKey: Bool; public let showsOverflowMenu: Bool
    public let defaultVoiceId: String; public let lastError: String?
}
public struct VoicesSettingsSnapshot: Codable, Equatable, Sendable {
    public let providers: [ProviderRowSnapshot]; public let summaryProvider: SummaryProvider
    public let summaryForm: SummaryForm; public let summaryConnected: Bool; public let summaryStatusText: String
}
public struct PersonasSettingsSnapshot: Codable, Equatable, Sendable {
    public let globalPersonaId: String?; public let personas: [PersonaChipSnapshot]
}
public struct AnnounceSettingsSnapshot: Codable, Equatable, Sendable {
    public let announcesTurnStart: Bool; public let announcesTurnFinish: Bool; public let prefixMode: PrefixMode
    public let customPrefix: String; public let introducesSessions: Bool; public let quietHoursEnabled: Bool
    public let quietHoursStart: UInt8; public let quietHoursEnd: UInt8
    public let bulletin: BulletinSettingsSnapshot
}
public struct PlatformEvidenceRowSnapshot: Codable, Equatable, Sendable {
    public let platformId: String; public let platformName: String; public let enabled: Bool
    public let link: PlatformLinkState; public let receivedReports: Int; public let healthStatus: String
}
public struct StatusSettingsSnapshot: Codable, Equatable, Sendable {
    public let activeFilter: StatusFilterId; public let retainedReportsCount: Int; public let maxSessionsLimit: Int
    public let maxReportsPerSession: Int; public let boundHookPort: UInt16?
    public let platformEvidence: [PlatformEvidenceRowSnapshot]; public let lastError: String?
}
public struct ShellSettingsSnapshot: Codable, Equatable, Sendable {
    public let windowTitle: String; public let activeTab: SettingsTabId; public let sidebarItems: [SettingsSidebarItemSnapshot]
    public let general: GeneralSettingsSnapshot; public let platforms: PlatformsSettingsSnapshot
    public let voices: VoicesSettingsSnapshot; public let personas: PersonasSettingsSnapshot
    public let announce: AnnounceSettingsSnapshot; public let status: StatusSettingsSnapshot
}
public struct OnboardingSourceRowSnapshot: Codable, Equatable, Sendable {
    public let platformId: String; public let platformName: String; public let brandTile: BrandTileSpec
    public let enabled: Bool; public let hookState: OnboardingHookState; public let hookStateLabel: String
}
public struct OnboardingSnapshot: Codable, Equatable, Sendable {
    public let windowTitle: String; public let currentStep: OnboardingStep; public let stepTitle: String
    public let steps: [OnboardingStep]; public let isCompleted: Bool; public let isDeferred: Bool
    public let previewSpeaker: SpeakerIdentity; public let selectedVoiceId: String
    public let sources: [OnboardingSourceRowSnapshot]; public let hasReadySource: Bool; public let hasReceivedReport: Bool
}
public struct WorkbenchSnapshot: Codable, Equatable, Sendable {
    public let apiVersion: UInt32; public let revision: UInt64; public let activationPolicy: ActivationPolicy
    public let visibleWindows: [ShellWindowId]; public let keyWindow: ShellWindowId?; public let menuBar: MenuBarSnapshot
    public let nowPlaying: NowPlayingSnapshot; public let recentDeliveries: [RecentDeliverySnapshot]
    public let capsule: CapsulePanelState; public let bulletin: BulletinOverlaySnapshot; public let lineupWall: LineupWallSnapshot
    public let voiceDrawer: VoiceDrawerSnapshot; public let settings: ShellSettingsSnapshot; public let onboarding: OnboardingSnapshot
}

public struct BulletinStyleChipSnapshot: Codable, Equatable, Identifiable, Sendable {
    public let preset: BulletinStylePreset; public let title: String; public let directiveHint: String; public let isSelected: Bool
    public var id: String { preset.rawValue }
}
public struct BulletinSettingsSnapshot: Codable, Equatable, Sendable {
    public let mode: BroadcastMode; public let surface: BulletinSurface; public let capacity: BulletinCapacity
    public let anchor: CornerAnchor; public let stylePreset: BulletinStylePreset
    public let stylePrompt: String; public let styleChips: [BulletinStyleChipSnapshot]
    public let decisionTriageEnabled: Bool
    public let geminiDecisionKeyConfigured: Bool
    public let geminiDecisionStatusText: String
}
public struct BulletinSlipSnapshot: Codable, Equatable, Identifiable, Sendable {
    public let conversationKey: ConversationKey; public let reportId: String; public let speaker: SpeakerIdentity
    public let brandTile: BrandTileSpec; public let projectTitle: String; public let sessionDisambiguator: String?
    public let headline: String; public let lead: String; public let highlights: [String]
    public let stage: BulletinStage; public let readState: SlipReadState; public let statusBadgeLabel: String
    public let turnCount: UInt32; public let updatedAtSecs: Int64; public let jumpLabel: String
    public let jumpFailure: JumpFailureReason?; public let jumpFailureText: String?
    public let axSlipId: String; public let axDismissId: String
    public var id: String { "\(conversationKey.platform):\(conversationKey.sessionKey)" }
}
public struct BulletinOverlaySnapshot: Codable, Equatable, Sendable {
    public let isVisible: Bool; public let mode: BroadcastMode; public let surface: BulletinSurface
    public let capacity: BulletinCapacity; public let anchor: CornerAnchor
    public let notchExpanded: Bool; public let overflowExpanded: Bool
    public let unreadCount: Int; public let visitedCount: Int
    public let overflowTotal: Int; public let overflowUnread: Int
    public let overflowBadgeLabel: String?; public let collapsedBadgeTitle: String
    public let collapsedBadgeHeadline: String; public let visibleSlips: [BulletinSlipSnapshot]
}
