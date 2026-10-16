import Foundation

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

    /// Lifecycle wording, verbatim from the pre-phase status strings.
    var statusText: String? {
        switch self {
        case .idle, .queued: nil
        case .preparing: "正在准备摘要／译文"
        case .synthesizing(let provider): "正在生成语音 · " + provider
        case .awaitingSystemVoice: "等待系统语音开始"
        case .playing(let voice): voice.map { "播放中 · " + $0 } ?? "播放中"
        case .cue(let label): "提示音 · " + label
        case .paused: "已暂停"
        case .held: "勿扰中 · 已准备，等待朗读"
        }
    }

    var indicator: PlaybackIndicator {
        switch self {
        case .idle: .init(motion: .still, tint: .neutral)
        case .queued: .init(motion: .still, tint: .pending)
        case .preparing: .init(motion: .breathe, tint: .active)
        case .synthesizing, .awaitingSystemVoice: .init(motion: .dots, tint: .active)
        case .playing, .cue: .init(motion: .pulse, tint: .active)
        case .paused: .init(motion: .still, tint: .neutral)
        case .held: .init(motion: .still, tint: .attention)
        }
    }

    func indicator(reduceMotion: Bool) -> PlaybackIndicator {
        var value = indicator
        if reduceMotion { value.motion = .still }
        return value
    }

    /// Spoken by VoiceOver; never relies on the dot's colour or motion.
    var accessibilityText: String {
        switch self {
        case .idle: "等待朗读"
        case .queued(let count): "\(count) 条等待播放"
        default: statusText ?? "等待朗读"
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
