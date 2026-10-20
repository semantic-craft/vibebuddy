import XCTest
import AVFoundation
import SonoriCore
@testable import SonoriApp

@MainActor private final class CuePlayer: SpeechAudioPlayer {
    var onCompletion: ((Bool) -> Void)?
    var isPlaying = false
    var volume: Float = 1
    var rate: Float = 1
    var failed = false
    func play() -> Bool { isPlaying = true; return true }
    func pause() { isPlaying = false }
    func stop() { isPlaying = false }
}
@MainActor final class ProgressCuePlaybackTests: XCTestCase {
    func testOrdinaryNeverUsesSpeechOrSummaryAndSupportsPauseSkip() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        try store.update { $0.paused = true }  // tests queue first and start with togglePause(); a fresh store listens since #236
        let profile = AgentProfile(id: .init(source: "fixture", accountScope: "local", stableAgentID: "a"), name: "Fixture", voice: .init(voiceID: "missing-system-voice", language: "en"))
        try store.save(profile)
        try store.receive(Report(nativeID: "one", agent: profile.id, text: "ordinary", occurredAt: .now), historical: false)
        let audio = CuePlayer(), speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, services: VoiceServices(credentials: MemoryVoiceCredentials()), makeAudioPlayer: { data in
            XCTAssertEqual(String(decoding: data.prefix(4), as: UTF8.self), "RIFF"); return audio
        }, processText: { _,_,_,_ in XCTFail("Cue must not process text"); throw TextProcessingFailure.network })
        player.togglePause()
        for _ in 0..<50 where !audio.isPlaying { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertTrue(audio.isPlaying); XCTAssertTrue(speech.submitted.isEmpty)
        XCTAssertNil(store.snapshot.reports.first?.actualVoice)
        player.togglePause(); XCTAssertFalse(audio.isPlaying)
        player.togglePause()
        for _ in 0..<50 where !audio.isPlaying { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertTrue(audio.isPlaying)
        player.skip()
        XCTAssertEqual(store.snapshot.reports.first?.playback, .skipped)
        XCTAssertTrue(store.snapshot.queue.isEmpty)
    }
    func testNativeAudioPlayerDeliversCompletionForSilentCue() async throws {
        guard ProcessInfo.processInfo.environment["SONORI_NATIVE_AUDIO_ACCEPTANCE"] == "1" else {
            throw XCTSkip("Opt-in native audio output with volume zero")
        }
        let audio = try NativeSpeechAudioPlayer(data: ChimeAudio.wave(.bell))
        audio.volume = 0
        let finished = expectation(description: "native audio completion")
        audio.onCompletion = { success in
            XCTAssertTrue(success)
            finished.fulfill()
        }
        defer { audio.onCompletion = nil; audio.stop() }
        XCTAssertTrue(audio.play())
        await fulfillment(of: [finished], timeout: 5)
        XCTAssertFalse(audio.isPlaying)
        XCTAssertFalse(audio.failed)
    }

    func testTenDistinctWavesDecodeAndHaveShortDuration() throws {
        var distinct = Set<Data>()
        for cue in ProgressChime.allCases {
            let data = ChimeAudio.wave(cue); distinct.insert(data)
            let player = try AVAudioPlayer(data: data)
            XCTAssertTrue((0.3...0.8).contains(player.duration))
        }
        XCTAssertEqual(distinct.count, 10)
    }
}
