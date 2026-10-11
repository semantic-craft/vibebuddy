import AVFoundation
import Foundation
import Testing
import SonoriAudio
@testable import SonoriUI

/// Local PCM silence exercises the actual platform player without provider calls or secrets.
private struct FixtureSpeech: SpeechSynthesizer {
    func synthesize(_ text: String, apiKey: String) async throws -> Data {
        var data = Data()
        func word(_ n: UInt16) { var v = n.littleEndian; withUnsafeBytes(of: &v) { data.append(contentsOf: $0) } }
        func integer(_ n: UInt32) { var v = n.littleEndian; withUnsafeBytes(of: &v) { data.append(contentsOf: $0) } }
        data.append(contentsOf: "RIFF".utf8); integer(4836)
        data.append(contentsOf: "WAVEfmt ".utf8); integer(16); word(1); word(1)
        integer(24000); integer(48000); word(2); word(16)
        data.append(contentsOf: "data".utf8); integer(4800); data.append(Data(repeating: 0, count: 4800))
        return data
    }
}

private final class CapturedVoices: @unchecked Sendable {
    private let lock = NSLock()
    private var values: [String] = []
    func append(_ value: String) { lock.lock(); defer { lock.unlock() }; values.append(value) }
    func snapshot() -> [String] { lock.lock(); defer { lock.unlock() }; return values }
}

@MainActor
struct PlaybackIntegrationTests {
    @Test func queuedAgentsKeepDistinctVoicesThroughNativePlayback() async throws {
        let captured = CapturedVoices()
        let reader = ReadAloud(automaticKey: { _ in "fixture-only" }, makeSynthesizer: {
            captured.append($0.effectiveVoice); return FixtureSpeech()
        })
        defer { reader.stop() }
        let a = SpeechSynthesisConfiguration(provider: .minimax, model: "fixture", voice: "agent-a", style: .sultry)
        let b = SpeechSynthesisConfiguration(provider: .minimax, model: "fixture", voice: "agent-b")
        reader.togglePause()
        reader.speak("A", id: "a", configuration: a)
        reader.speak("B", id: "b", configuration: b)
        #expect(captured.snapshot().isEmpty)
        reader.togglePause()
        let deadline = ContinuousClock.now + .seconds(5)
        while reader.busy && ContinuousClock.now < deadline { try await Task.sleep(for: .milliseconds(20)) }
        #expect(!reader.busy)
        #expect(reader.status == "Playback complete")
        #expect(captured.snapshot() == ["agent-a", "agent-b"])
        #expect(reader.canReplay)
        reader.replayLatest(configuration: a)
        let replayDeadline = ContinuousClock.now + .seconds(5)
        while reader.busy && ContinuousClock.now < replayDeadline { try await Task.sleep(for: .milliseconds(20)) }
        #expect(reader.status == "Playback complete")
        #expect(captured.snapshot() == ["agent-a", "agent-b", "agent-a"])
    }
}
