import XCTest
@testable import SonoriApp

@MainActor private final class ControlledAudio: SpeechAudioPlayer {
    var onCompletion: ((Bool) -> Void)?
    var isPlaying = false
    var volume: Float = 1
    var rate: Float = 1
    var plays = 0
    func play() -> Bool { plays += 1; isPlaying = true; return true }
    func pause() { isPlaying = false }
    func stop() { isPlaying = false }
}

@MainActor final class AudioExecutionTests: XCTestCase {
    func testGeneratedAudioWaitsForResumeAndCompletesWhilePaused() async throws {
        let audio = ControlledAudio()
        let ready = expectation(description: "audio generated")
        let began = expectation(description: "started")
        let execution = AudioExecution(makePlayer: { _ in ready.fulfill(); return audio })
        execution.update(paused: true, startBlocked: false)
        let task = Task {
            try await execution.run(volume: 0.4, generate: { Data([1]) }, beforeStart: {}, onStart: { began.fulfill() })
        }
        await fulfillment(of: [ready], timeout: 2)
        XCTAssertEqual(audio.plays, 0)
        execution.update(paused: false, startBlocked: false)
        execution.update(paused: true, startBlocked: false)
        // Enqueued behind the resumed execution, so the assertion observes its gate recheck.
        await Task { @MainActor in XCTAssertEqual(audio.plays, 0) }.value
        execution.update(paused: false, startBlocked: false)
        await fulfillment(of: [began], timeout: 2)
        XCTAssertEqual(audio.plays, 1)
        execution.update(paused: true, startBlocked: false)
        audio.onCompletion?(true)
        try await task.value
        execution.update(paused: false, startBlocked: false)
        XCTAssertEqual(audio.plays, 1, "A completed clip must never be resumed")
    }

    func testStoreRefreshBeforeTerminalCallbackCannotRestartFinishedAudio() async throws {
        let audio = ControlledAudio(), began = expectation(description: "began")
        let execution = AudioExecution(makePlayer: { _ in audio })
        let task = Task { try await execution.run(volume: 1, generate: { Data() }, beforeStart: {}, onStart: { began.fulfill() }) }
        await fulfillment(of: [began], timeout: 2)
        audio.isPlaying = false
        execution.update(paused: false, startBlocked: false)
        execution.update(paused: true, startBlocked: false)
        execution.update(paused: false, startBlocked: false)
        XCTAssertEqual(audio.plays, 1)
        audio.onCompletion?(true)
        try await task.value
    }

    func testQuietGateOnlyBlocksInitialStart() async throws {
        let audio = ControlledAudio()
        let ready = expectation(description: "ready")
        let began = expectation(description: "began")
        let execution = AudioExecution(makePlayer: { _ in ready.fulfill(); return audio })
        execution.update(paused: false, startBlocked: true)
        let task = Task { try await execution.run(volume: 1, generate: { Data() }, beforeStart: {}, onStart: { began.fulfill() }) }
        await fulfillment(of: [ready], timeout: 2)
        XCTAssertEqual(audio.plays, 0)
        execution.update(paused: false, startBlocked: false)
        await fulfillment(of: [began], timeout: 2)
        execution.update(paused: true, startBlocked: true)
        execution.update(paused: false, startBlocked: true)
        XCTAssertEqual(audio.plays, 2, "Quiet mode does not interrupt an already announced clip")
        audio.onCompletion?(true)
        try await task.value
    }

    func testCancelWhileWaitingForResumeReleasesClipAndAllowsNextPlayback() async throws {
        let audio = ControlledAudio(), ready = expectation(description: "audio ready")
        var constructed = 0
        let execution = AudioExecution(makePlayer: { _ in
            constructed += 1
            if constructed == 1 { ready.fulfill() }
            return audio
        })
        execution.update(paused: true, startBlocked: false)
        let waiting = Task {
            try await execution.run(volume: 1, generate: { Data() },
                beforeStart: { XCTFail("Cancelled clip must not start") }, onStart: {})
        }
        await fulfillment(of: [ready], timeout: 2)
        execution.cancel()
        do { try await waiting.value; XCTFail("Expected cancellation") } catch is CancellationError {}
        XCTAssertEqual(audio.plays, 0)
        XCTAssertNil(audio.onCompletion)
        execution.update(paused: false, startBlocked: false)
        let began = expectation(description: "next clip began")
        let next = Task {
            try await execution.run(volume: 1, generate: { Data() }, beforeStart: {}, onStart: { began.fulfill() })
        }
        await fulfillment(of: [began], timeout: 2)
        XCTAssertEqual(audio.plays, 1)
        audio.onCompletion?(true)
        try await next.value
    }

    func testCancelledGenerationAndOldCompletionCannotAffectNextClip() async throws {
        let audio = ControlledAudio()
        let generating = expectation(description: "generation waiting")
        var release: CheckedContinuation<Data, Never>?
        let execution = AudioExecution(makePlayer: { _ in audio })
        let old = Task {
            try await execution.run(volume: 1, generate: {
                await withCheckedContinuation { release = $0; generating.fulfill() }
            }, beforeStart: { XCTFail("Cancelled generation must not start") }, onStart: {})
        }
        await fulfillment(of: [generating], timeout: 2)
        execution.cancel()
        release?.resume(returning: Data([1]))
        do { try await old.value; XCTFail("Expected cancellation") } catch is CancellationError {}
        XCTAssertEqual(audio.plays, 0)
        let firstStarted = expectation(description: "first started")
        let first = Task { try await execution.run(volume: 1, generate: { Data() }, beforeStart: {}, onStart: { firstStarted.fulfill() }) }
        await fulfillment(of: [firstStarted], timeout: 2)
        let stale = audio.onCompletion
        execution.cancel()
        do { try await first.value; XCTFail("Expected cancellation") } catch is CancellationError {}
        let nextStarted = expectation(description: "next started")
        let next = Task { try await execution.run(volume: 1, generate: { Data() }, beforeStart: {}, onStart: { nextStarted.fulfill() }) }
        await fulfillment(of: [nextStarted], timeout: 2)
        stale?(false)
        XCTAssertTrue(audio.isPlaying)
        audio.onCompletion?(true)
        try await next.value
        XCTAssertEqual(audio.plays, 2)
    }
}
