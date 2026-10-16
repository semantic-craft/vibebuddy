import Foundation
import SonoriAudio

/// The single source of a report's read-aloud lifecycle (#130).
/// Interface status text and indicators derive from this; one-off notices
/// (preview ended, save failures) stay in `PlaybackController.status` only.
enum PlaybackPhase: Equatable {
    case idle
    case queued(count: Int)
    case preparing
    case synthesizing(provider: String)
    case awaitingSystemVoice
    case playing(voice: String?)
    case cue(label: String)
    case paused
    case held
    /// One short retry of the same voice after a rate limit (#133).
    case backingOff(provider: String, retryAt: Date)
    /// Terminal for one report; held until the next report starts (#134).
    case failed(provider: String, reason: PlaybackFailureReason)

    /// Lifecycle wording, verbatim from the pre-phase status strings.
    var statusText: String? { statusText(now: .now) }

    func statusText(now: Date) -> String? {
        switch self {
        case .backingOff(let provider, let retryAt):
            let seconds = max(0, Int((retryAt.timeIntervalSince(now)).rounded(.up)))
            return LineupCatalog.providerName(provider) + " 限流 · " + (seconds > 0 ? "\(seconds) 秒后重试" : "正在重试")
        case .idle, .queued: return nil
        case .preparing: return "正在准备摘要／译文"
        case .synthesizing(let provider): return "正在生成语音 · " + provider
        case .awaitingSystemVoice: return "等待系统语音开始"
        case .playing(let voice): return voice.map { "播放中 · " + $0 } ?? "播放中"
        case .cue(let label): return "提示音 · " + label
        case .paused: return "已暂停"
        case .held: return "勿扰中 · 已准备，等待朗读"
        case .failed(let provider, let reason):
            guard let label = reason.label else { return "播放失败" }
            return LineupCatalog.providerName(provider) + " 生成失败 · " + label
        }
    }

    /// Short trailing note for the capsule; nil when the dot alone suffices.
    func capsuleNote(now: Date) -> String? {
        switch self {
        case .backingOff(_, let retryAt):
            let seconds = max(0, Int((retryAt.timeIntervalSince(now)).rounded(.up)))
            return seconds > 0 ? "\(seconds) 秒后重试" : "正在重试"
        case .failed: return "失败"
        default: return nil
        }
    }
    /// Whether the wording changes with time and needs a per-second refresh.
    var isCountingDown: Bool { if case .backingOff = self { true } else { false } }

    var indicator: PlaybackIndicator {
        switch self {
        case .idle: .init(motion: .still, tint: .neutral)
        case .queued: .init(motion: .still, tint: .pending)
        case .preparing: .init(motion: .breathe, tint: .active)
        case .synthesizing, .awaitingSystemVoice: .init(motion: .dots, tint: .active)
        case .playing, .cue: .init(motion: .pulse, tint: .active)
        case .paused: .init(motion: .still, tint: .neutral)
        case .held, .backingOff: .init(motion: .still, tint: .attention)
        case .failed: .init(motion: .still, tint: .failure)
        }
    }

    func indicator(reduceMotion: Bool) -> PlaybackIndicator {
        var value = indicator
        if reduceMotion { value.motion = .still }
        return value
    }

    /// Spoken by VoiceOver; never relies on the dot's colour or motion.
    var accessibilityText: String { accessibilityText(now: .now) }

    func accessibilityText(now: Date) -> String {
        switch self {
        case .idle: "等待朗读"
        case .queued(let count): "\(count) 条等待播放"
        default: statusText(now: now) ?? "等待朗读"
        }
    }
}

struct PlaybackIndicator: Equatable {
    enum Motion: Equatable { case still, breathe, dots, pulse }
    /// System semantic tints only: active = blue, pending = purple, attention = orange, failure = red.
    enum Tint: Equatable { case neutral, active, pending, attention, failure }
    var motion: Motion
    var tint: Tint
}

/// Display-only grouping of why a report did not play; never changes fallback rules (#134).
enum PlaybackFailureReason: Equatable {
    case rateLimited, quota, credentials, network, invalidAudio
    /// Not a synthesis failure (language mismatch, oversized text, save errors, …).
    case other

    var label: String? {
        switch self {
        case .rateLimited: "限流"
        case .quota: "额度不足"
        case .credentials: "凭据或配置有误"
        case .network: "网络问题"
        case .invalidAudio: "音频无效"
        case .other: nil
        }
    }

    init(_ error: Error?) {
        switch error {
        case let failure as SpeechSynthesisFailure:
            switch failure {
            case .rateLimited: self = .rateLimited
            case .quotaExceeded: self = .quota
            case .rejected, .configuration: self = .credentials
            case .keychainDenied, .keychainTimedOut: self = .credentials
            case .unreachable, .timedOut, .transport: self = .network
            case .emptyAudio, .excessiveAudio: self = .invalidAudio
            }
        case let failure as AudioExecution.Failure:
            self = failure == .decode ? .invalidAudio : .other
        default: self = .other
        }
    }
}
