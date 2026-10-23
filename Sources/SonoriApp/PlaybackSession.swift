import Foundation
import SonoriCore

/// One report's or one voice preview's playback, from admission until it ends. The controller
/// holds at most one; `nil` means nothing is in flight. What the user sees (synthesizing,
/// backing off, playing, paused, held) stays in `PlaybackPhase`; this records what is running.
/// Which speaker a preview plays and with which delivery (#321), so the control that started it
/// reads 「停止」. A voice-list audition counts as the speaker's own preview.
struct PreviewTarget: Equatable {
    let speaker: AgentIdentity
    /// A delivery preset id for 对比试听, "" for the persona's own, nil for what is saved.
    let delivery: String?
}

struct PlaybackSession {
    /// A voice preview. Previews never touch the inbox and pause on their own.
    struct Preview { var voice: VoiceProfile; var paused = false; var target: PreviewTarget? = nil }
    enum Subject {
        case report(SpeechJob), preview(Preview)
        var voice: VoiceProfile {
            switch self {
            case .report(let job): job.voice
            case .preview(let preview): preview.voice
            }
        }
    }
    enum Stage {
        /// Summary or translation of the report text.
        case preparing(Task<Void, Never>)
        /// A cloud voice or progress chime, from synthesis through backoff to the end of audio.
        /// Callbacks from an attempt that is no longer this one carry another generation.
        case cloud(generation: UUID)
        /// System voice chunks; `utterance` is the one handed to the synthesizer, if any.
        case system(utterance: ObjectIdentifier?, remaining: [String])
    }
    var subject: Subject
    var stage: Stage
    /// The report was marked started and announced; a fallback attempt keeps this.
    var announced = false
    /// Saved with the report when Sonori switched voices on its own.
    var fallbackNote: String?
    /// The phase to show again when a pause ends.
    var phaseBeforePause: PlaybackPhase?
    /// Set while a report that will not be read says so instead; the report then ends failed
    /// with this refusal, whatever happens to the notice.
    var notice: SpeechPlan.Refusal?

    var job: SpeechJob? {
        if case .report(let job) = subject { job } else { nil }
    }
    var preview: Preview? {
        get { if case .preview(let preview) = subject { preview } else { nil } }
        set { if let newValue, self.preview != nil { subject = .preview(newValue) } }
    }
    var voice: VoiceProfile { subject.voice }
    func isCloud(_ generation: UUID) -> Bool {
        if case .cloud(let current) = stage { current == generation } else { false }
    }
    func isSpeaking(_ utterance: ObjectIdentifier) -> Bool {
        if case .system(utterance?, _) = stage { true } else { false }
    }
}
