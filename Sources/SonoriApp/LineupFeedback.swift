import SwiftUI
import SonoriCore

/// What a lineup row says about how a speaker's reports are read (#318): one vocabulary for the
/// row label, its VoiceOver value and the symbol, so 手动朗读 and 项目静音 never share a word.
enum SpeakerStanding: Equatable {
    /// The speaker's report in flight, which outranks the saved settings.
    enum Playback { case reading, paused }
    case reading, paused, muted, manual, automatic
    init(automatic: Bool, muted: Bool, reading: Playback?) {
        switch reading {
        case .reading?: self = .reading
        case .paused?: self = .paused
        case nil: self = muted ? .muted : automatic ? .automatic : .manual
        }
    }
    /// The row label; nil for the common case, so rows stay quiet.
    var label: String? {
        switch self {
        case .reading: "正在朗读"
        case .paused: "朗读已暂停"
        case .muted: "已静音 · 只记不播"
        case .manual: "手动朗读"
        case .automatic: nil
        }
    }
    /// The VoiceOver value fragment, a full phrase for every state.
    var spoken: String {
        switch self {
        case .reading: "正在朗读"
        case .paused: "朗读已暂停"
        case .muted: "项目已静音，回报只记不播"
        case .manual: "手动朗读，收到回报不自动播"
        case .automatic: "自动朗读"
        }
    }
    var symbol: String {
        switch self {
        case .reading, .paused: "waveform"
        case .muted: "speaker.slash"
        case .manual: "hand.raised"
        case .automatic: "speaker.wave.2"
        }
    }
}

/// One preview at a time (#321): the row action, 「试听当前组合」 and the compare chips read the
/// same target and toggle the same way. Starting another target stops the current one first; a
/// refusal (a report is being read, the system voice is missing) goes to the lineup notice.
@MainActor struct SpeakerPreview {
    let profile: AgentProfile
    let player: PlaybackController
    let model: AppModel
    /// A delivery preset id for 对比试听, "" for the persona's own; nil previews what is saved.
    var delivery: String? = nil
    var target: PreviewTarget { PreviewTarget(speaker: profile.id, delivery: delivery) }
    var isPlaying: Bool { player.previewTarget == target }
    func toggle() {
        let wasPlaying = isPlaying
        if player.isPreviewing { player.skip() }
        guard !wasPlaying else { return }
        if !player.preview(profile, delivery: delivery) { model.notice = player.status }
    }
    /// `idle` while nothing of this target plays, 「停止」 while it does.
    func title(_ idle: String) -> String { isPlaying ? "停止" : idle }
    /// The lineup row's trailing action: 「试听 X」 or 「停止试听 X」.
    func rowAction(id: String) -> SonoriRowAction {
        let name = model.displayName(profile)
        return SonoriRowAction(id: id, title: isPlaying ? "停止试听 \(name)" : "试听 \(name)", symbol: isPlaying ? "stop.fill" : "play.fill") { toggle() }
    }
}
