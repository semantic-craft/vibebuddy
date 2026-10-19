import Foundation
import SonoriCore

/// One thing being read aloud: a queued report or a voice preview, and the engine saying it.
/// `PlaybackController` holds at most one; `nil` means nothing is in flight. Ending a session
/// drops all of its state at once, so no flag can outlive the report it belonged to.
struct PlaybackSession {
    /// A voice preview. Previews never touch the inbox and pause on their own.
    struct Preview { var voice: VoiceProfile; var paused = false }
    enum Owner { case report(SpeechJob), preview(Preview) }
    enum Engine {
        /// Owned but not started yet; `begin` picks the engine right away.
        case pending
        /// Summary or translation in progress.
        case preparing(Task<Void, Never>)
        /// Cloud voice or cue chime. Async work checks its generation before touching state.
        case cloud(generation: UUID)
        /// System voice, one utterance at a time; `utterance` is nil between chunks.
        case system(utterance: ObjectIdentifier?, remaining: [String])
    }

    var owner: Owner
    var engine: Engine = .pending
    /// The report's start was saved and announced; set once, before any audio of this report.
    var announced = false
    /// Stored with the report when a fallback voice reads it.
    var fallbackNote: String?

    var job: SpeechJob? { if case .report(let job) = owner { job } else { nil } }
    var preview: Preview? {
        get { if case .preview(let preview) = owner { preview } else { nil } }
        set { if let newValue { owner = .preview(newValue) } }
    }
    var voice: VoiceProfile {
        switch owner {
        case .report(let job): job.voice
        case .preview(let preview): preview.voice
        }
    }
    var isCloud: Bool { if case .cloud = engine { true } else { false } }
    var isPreparing: Bool { if case .preparing = engine { true } else { false } }
    var utterance: ObjectIdentifier? { if case .system(let utterance, _) = engine { utterance } else { nil } }
    func owns(cloud generation: UUID) -> Bool {
        if case .cloud(let current) = engine { current == generation } else { false }
    }
    func cancelPreparation() { if case .preparing(let task) = engine { task.cancel() } }
}
