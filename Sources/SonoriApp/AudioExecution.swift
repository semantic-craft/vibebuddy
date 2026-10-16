import Foundation

/// Owns one generated clip, including suspended generation, start gating and terminal delivery.
/// Queue policy, fallback selection and persistence belong to PlaybackController.
@MainActor final class AudioExecution {
    enum Failure: Error { case startRejected, resumeRejected, decode }
    private let makePlayer: (Data) throws -> any SpeechAudioPlayer
    private var generation = UUID()
    private var player: (any SpeechAudioPlayer)?
    private var waiter: CheckedContinuation<Void, Error>?
    private var gate: CheckedContinuation<Void, Error>?
    private var paused = false
    private var startBlocked = false
    private var started = false
    private var needsResume = false
    var onSpeakingChanged: (Bool) -> Void = { _ in }
    /// Generated audio is waiting only on Do Not Disturb (not on pause).
    var onHeld: () -> Void = {}

    init(makePlayer: @escaping (Data) throws -> any SpeechAudioPlayer) { self.makePlayer = makePlayer }

    func update(paused: Bool, startBlocked: Bool) {
        let wasPaused = self.paused
        self.paused = paused; self.startBlocked = startBlocked
        if started, let player {
            if paused && !wasPaused {
                needsResume = player.isPlaying
                player.pause(); onSpeakingChanged(false)
            } else if !paused && wasPaused && needsResume {
                needsResume = false
                if player.play() { onSpeakingChanged(true) }
                else { complete(.failure(Failure.resumeRejected)) }
            }
        }
        if !paused && !startBlocked { let pending = gate; gate = nil; pending?.resume() }
    }

    func cancel() {
        generation = UUID()
        player?.onCompletion = nil
        player?.stop(); player = nil; started = false; needsResume = false
        let pending = gate; gate = nil; pending?.resume(throwing: CancellationError())
        complete(.failure(CancellationError()))
    }

    func run(volume: Float, rate: Float = 1,
             generate: () async throws -> Data,
             beforeStart: () throws -> Void,
             onStart: () -> Void) async throws {
        generation = UUID()
        let token = generation
        let data = try await generate()
        try Task.checkCancellation()
        guard generation == token else { throw CancellationError() }
        let audio = try makePlayer(data)
        audio.volume = volume; audio.rate = rate
        player = audio
        defer {
            if generation == token {
                audio.onCompletion = nil; audio.stop(); player = nil; started = false; needsResume = false
            }
        }
        while paused || startBlocked {
            try Task.checkCancellation()
            guard generation == token else { throw CancellationError() }
            if startBlocked && !paused { onHeld() }
            try await withCheckedThrowingContinuation { gate = $0 }
        }
        try Task.checkCancellation()
        guard generation == token else { throw CancellationError() }
        try beforeStart()
        try await withCheckedThrowingContinuation { continuation in
            waiter = continuation
            audio.onCompletion = { [weak self] success in
                guard let self, self.generation == token else { return }
                self.complete(success ? .success(()) : .failure(Failure.decode))
            }
            guard audio.play() else { complete(.failure(Failure.startRejected)); return }
            started = true
            onSpeakingChanged(true)
            onStart()
        }
    }

    private func complete(_ result: Result<Void, Error>) {
        guard let pending = waiter else { return }
        waiter = nil; started = false; needsResume = false
        onSpeakingChanged(false)
        pending.resume(with: result)
    }
}
