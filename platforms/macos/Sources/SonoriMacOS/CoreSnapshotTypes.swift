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
        case .onboarding: return "开始使用 VibeBuddy"
        case .menuPanelPreview: return "VibeBuddy"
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
        case "preset":
            self = .preset(corner: try c.decode(ScreenCorner.self, forKey: .corner))
        case "customNormalized":
            self = .customNormalized(
                xMilli: try c.decode(UInt16.self, forKey: .xMilli),
                yMilli: try c.decode(UInt16.self, forKey: .yMilli),
                growDownward: try c.decode(Bool.self, forKey: .growDownward)
            )
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .kind, in: c, debugDescription: other)
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .preset(let corner):
            try c.encode("preset", forKey: .kind)
            try c.encode(corner, forKey: .corner)
        case .customNormalized(let x, let y, let down):
            try c.encode("customNormalized", forKey: .kind)
            try c.encode(x, forKey: .xMilli)
            try c.encode(y, forKey: .yMilli)
            try c.encode(down, forKey: .growDownward)
        }
    }
}

public enum StyleCategory: String, Codable, CaseIterable, Equatable, Sendable { case editorial, character }
public enum BulletinStage: String, Codable, Equatable, Sendable { case instant, refined }
public enum SlipReadState: String, Codable, Equatable, Sendable { case unread, visited }
public enum JumpFailureReason: String, Codable, Equatable, Sendable {
    case sessionClosed, appNotRunning, accessibilityUnavailable
}

public struct ConversationKey: Codable, Hashable, Sendable {
    public let platform: String
    public let sessionKey: String
    public init(platform: String, sessionKey: String) {
        self.platform = platform
        self.sessionKey = sessionKey
    }
}

public struct SpeakerIdentity: Codable, Hashable, Sendable {
    public let source: String
    public let sessionId: String

    public init(source: String, sessionId: String) {
        self.source = source
        self.sessionId = sessionId
    }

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
            try c.encode("timed", forKey: .mode)
            try c.encode(untilSecs, forKey: .untilSecs)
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
           let str = try? single.decode(String.self), str == "idle" {
            self = .idle
            return
        }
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
        case .idle:
            var s = encoder.singleValueContainer()
            try s.encode("idle")
        case .preparing(let id, let g):
            var c = encoder.container(keyedBy: OuterKeys.self)
            try c.encode(ReportGen(report_id: id, generation: g), forKey: .preparing)
        case .speaking(let id, let g):
            var c = encoder.container(keyedBy: OuterKeys.self)
            try c.encode(ReportGen(report_id: id, generation: g), forKey: .speaking)
        case .paused(let n):
            var c = encoder.container(keyedBy: OuterKeys.self)
            try c.encode(PausedBody(pending_count: n), forKey: .paused)
        case .failed(let id, let r):
            var c = encoder.container(keyedBy: OuterKeys.self)
            try c.encode(FailedBody(report_id: id, reason_code: r), forKey: .failed)
        }
    }
}

public enum ReportPlaybackState: String, Codable, CaseIterable, Equatable, Sendable {
    case queued, playing, played, skipped, failed
}
public enum OverriddenField: String, Codable, CaseIterable, Equatable, Sendable {
    case voice, persona, readingMode, promptRule
}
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

public enum DrawerComboField: String, Codable, CaseIterable, Equatable, Sendable { case voice, persona, shape }
public enum VoiceProviderId: String, Codable, CaseIterable, Equatable, Sendable {
    case grok, qwen, openai, doubao, minimax, gemini, mimo, deepseek, edgeTTS
}

public enum SummaryForm: String, Codable, CaseIterable, Equatable, Sendable {
    case short, standard, detailed

    public var title: String {
        switch self {
        case .short: return "简短"
        case .standard: return "标准"
        case .detailed: return "详尽"
        }
    }
}

public enum SettingsTabId: String, Codable, CaseIterable, Equatable, Sendable {
    case general, platforms, voices, personas, announce, status, about
}
public enum ShellShortcut: String, Codable, CaseIterable, Equatable, Sendable {
    case search, lineupToggle, settingsOpen, playbackTogglePause, playbackSkip, playbackQuiet
}
public enum SpeakerPolicy: String, Codable, CaseIterable, Equatable, Sendable { case platform, project }
public enum ProviderAction: String, Codable, CaseIterable, Equatable, Sendable {
    case connect, test, retest, retryRead
}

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

public enum OnboardingHookState: String, Codable, CaseIterable, Equatable, Sendable {
    case listener, missing, installed, pluginReceived
}

public struct BrandTileSpec: Codable, Equatable, Sendable {
    public let id: String
    public let label: String
    public let hexColor: String
    public let iconKind: String
    public let iconToken: String

    public init(id: String, label: String, hexColor: String, iconKind: String, iconToken: String) {
        self.id = id
        self.label = label
        self.hexColor = hexColor
        self.iconKind = iconKind
        self.iconToken = iconToken
    }
}

public struct PlatformLinkState: Codable, Equatable, Sendable {
    public let state: String
    public let count: Int?
}

public struct VoiceSourcePayload: Codable, Equatable, Sendable {
    public let kind: String
    public let speaker: SpeakerIdentity?
}

public struct VoiceResolution: Codable, Equatable, Sendable {
    public let speaker: SpeakerIdentity
    public let voiceId: String
    public let source: VoiceSourcePayload
}

public struct ProviderConnectionState: Codable, Equatable, Sendable {
    public let state: String
    public let envManaged: Bool?
    public let reason: String?
}
