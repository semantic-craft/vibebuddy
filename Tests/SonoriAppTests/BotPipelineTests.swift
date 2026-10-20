import XCTest
import SonoriAudio
@testable import SonoriCore
@testable import SonoriApp

private actor BotSpeechCalls {
    var values: [(String, String)] = []
    func record(_ voice: String, _ text: String) { values.append((voice, text)) }
}
private struct BotSynth: SpeechSynthesizer {
    let voice: String; let calls: BotSpeechCalls
    func synthesize(_ text: String, apiKey: String) async throws -> Data {
        await calls.record(voice, text); return Data([1])
    }
}
@MainActor private final class BotAudio: SpeechAudioPlayer {
    var onCompletion: ((Bool) -> Void)?
    var isPlaying = false; var volume: Float = 1; var rate: Float = 1; var failed = false
    func play() -> Bool { Task { @MainActor in self.onCompletion?(true) }; return true }
    func pause() {}
    func stop() {}
}
@MainActor final class BotPipelineTests: XCTestCase {
    func testTwoBotsRetainIdentityAndVoiceThroughReceiptSummaryAndPlayback() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriBotPipeline-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let prefix = "sand.client.slice.account.fixture"
        func file(_ key: String) -> URL { root.appendingPathComponent(BotCacheSource.encodeKey(prefix + key) + ".blob") }
        func write(_ value: Any, _ url: URL) throws { try JSONSerialization.data(withJSONObject: ["value": value]).write(to: url, options: .atomic) }
        try write(["rows": ["a", "b"].map { ["id": $0, "name": "Bot \($0)", "isGroup": false] as [String: Any] }], file(".roster.last-roster"))
        let paths = [file(".transcript.replicas.a"), file(".transcript.replicas.b")]
        for path in paths { try write(["entries": []], path) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let keys = MemoryVoiceCredentials(); try keys.save("fixture", for: .grok)
        let calls = BotSpeechCalls()
        let services = VoiceServices(credentials: keys, makeSynthesizer: { BotSynth(voice: $0.voice, calls: calls) })
        let model = AppModel(store: store, startMonitoring: false, voiceServices: services, sourceRoots: SourceRoots(home: root))
        model.player.doNotDisturb = true // This harness supplies the single playback owner below.
        for path in paths { await model.attach(path, source: "grok-bot-cache") }
        XCTAssertEqual(store.snapshot.agents.count, 2)
        store.isPinned = { _ in true } // keep every round's report in memory for the assertions below
        for original in store.snapshot.agents {
            var profile = original
            profile.voice = VoiceProfile(voiceID: original.id.stableAgentID == "a" ? "eve" : "ara", language: "ja-JP", provider: "grok")
            profile.overridesDefaults = true; profile.milestoneRule.announcement = .all
            var reading = ReadingSettings(); reading.summary = true; reading.language = .ja; profile.reading = reading
            try store.save(profile)
        }
        var service = TextServiceSettings(); service.endpoint = "https://example.invalid/"; service.model = "fixture"
        try store.update { $0.textService = service }
        await model.poll()
        let player = PlaybackController(store: store, services: services, makeAudioPlayer: { _ in BotAudio() }, processText: { text, reading, _, _ in
            XCTAssertTrue(text.hasPrefix("fixture")); XCTAssertEqual(reading.language, .ja)
            return ProcessedText(text: "修正が完了しました。実際の音声は未確認です。", settings: reading, model: "fixture")
        })
        for round in 0..<3 {
            for (i, path) in paths.enumerated() {
                // The native replica spelling remains unchanged: no author; requestId + seq.
                try write(["entries": [["id": "r\(round)", "kind": "send-message", "requestId": "fixture", "seq": round,
                    "timestampMs": Date().timeIntervalSince1970 * 1000,
                    "message": ["type": "text", "content": "fixture bot \(i) round \(round)"]]]], path)
            }
            await model.poll()
            // The player below may already be speaking the first of the two; count receipts, not the queue.
            XCTAssertEqual(store.snapshot.reports.filter { $0.nativeID == "r\(round)" }.count, 2)
            if store.snapshot.paused { player.togglePause() } else { player.pump() }
            let deadline = Date().addingTimeInterval(3)
            while !store.snapshot.queue.isEmpty && Date() < deadline { try await Task.sleep(for: .milliseconds(20)) }
            XCTAssertTrue(store.snapshot.queue.isEmpty)
        }
        let played = store.snapshot.reports
        XCTAssertEqual(played.count, 6); XCTAssertTrue(played.allSatisfy { $0.playback == .played && $0.summary != nil })
        for report in played { XCTAssertEqual(report.actualVoice?.voiceID, report.agent.stableAgentID == "a" ? "eve" : "ara") }
        let captured = await calls.values
        XCTAssertEqual(captured.count, 6); XCTAssertEqual(Set(captured.map(\.0)), ["eve", "ara"])
        XCTAssertTrue(captured.allSatisfy { $0.1.contains("Grok Botから、") && $0.1.contains("実際の音声は未確認") })
        let restored = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        XCTAssertEqual(Set(restored.snapshot.agents.map(\.id)), Set(store.snapshot.agents.map(\.id)))
        XCTAssertEqual(restored.snapshot.agents.map(\.voice), store.snapshot.agents.map(\.voice))
        XCTAssertEqual(restored.snapshot.sourcePreferences?.grokScope, store.snapshot.sourcePreferences?.grokScope)
    }
}
