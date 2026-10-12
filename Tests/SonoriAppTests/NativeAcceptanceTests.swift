import XCTest
import AVFoundation
import SonoriCore
@testable import SonoriApp

@MainActor final class NativeAcceptanceTests: XCTestCase {
    func testFullTextChunksPreserveAllCharacters() {
        let text = String(repeating: "这是一条超过两千字符的完整回报。🌍", count: 220)
        let chunks = PlaybackController.chunks(text)
        XCTAssertGreaterThan(chunks.count, 3)
        XCTAssertEqual(chunks.joined(), text)
        XCTAssertTrue(chunks.allSatisfy { $0.count <= 700 })
    }
    func testRealCodexReadOnlyAcceptance() throws {
        guard let path = ProcessInfo.processInfo.environment["SONORI_CODEX_ACCEPTANCE_PATH"] else { throw XCTSkip("Opt-in real source acceptance") }
        let batch = try CodexSource.read(url: URL(fileURLWithPath: path), scope: "acceptance-isolated")
        guard !batch.reports.isEmpty else { XCTFail("A real completed report is required"); return }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriRealSource-\(UUID())/inbox.json")
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url)
        let voice = try XCTUnwrap(PlaybackController.defaultVoice)
        try store.save(AgentProfile(id: batch.identity, name: "Codex acceptance", voice: voice))
        for report in batch.reports { try store.receive(report, historical: true) }
        XCTAssertTrue(store.snapshot.queue.isEmpty)
        let count = store.snapshot.reports.count
        let recovered = try InboxStore(url: url)
        for report in batch.reports { XCTAssertFalse(try recovered.receive(report, historical: false)) }
        XCTAssertEqual(recovered.snapshot.reports.count, count)
        XCTAssertTrue(recovered.snapshot.queue.isEmpty)
        print("REAL_SOURCE_PASS reports=\(count) restart=pass duplicate=pass historical_queue=0")
    }
    func testNativeVoicePlaybackPauseSkipReplay() async throws {
        guard ProcessInfo.processInfo.environment["SONORI_NATIVE_ACCEPTANCE"] == "1" else { throw XCTSkip("Opt-in audible system speech") }
        let voice = try XCTUnwrap(PlaybackController.defaultVoice)
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriNative-\(UUID())/inbox.json")
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url)
        let player = PlaybackController(store: store)
        let agent = AgentProfile(id: AgentIdentity(source: "acceptance", accountScope: "isolated", stableAgentID: "a"), name: "声音测试", voice: voice)
        try store.save(agent)
        let report = Report(nativeID: "native-1", agent: agent.id, text: "★ 这是 Sonori 系统语音验收示例。用于验证暂停、跳过与重新播放。", occurredAt: .now)
        try store.receive(report, historical: false)
        player.togglePause()
        try await Task.sleep(for: .seconds(1))
        XCTAssertNotNil(player.current)
        player.togglePause()
        XCTAssertTrue(store.snapshot.paused)
        try await Task.sleep(for: .milliseconds(400))
        XCTAssertEqual(store.snapshot.reports[0].playback, .playing)
        XCTAssertTrue(player.isPlatformPaused)
        player.skip()
        XCTAssertEqual(store.snapshot.reports[0].playback, .skipped)
        XCTAssertFalse(store.snapshot.reports[0].isRead)
        try store.enqueue(report.id)
        player.togglePause()
        let deadline = Date().addingTimeInterval(40)
        while store.snapshot.reports[0].playback != .played && Date() < deadline { try await Task.sleep(for: .milliseconds(100)) }
        XCTAssertEqual(store.snapshot.reports[0].playback, .played, player.status)
        XCTAssertTrue(store.snapshot.queue.isEmpty)
        XCTAssertFalse(store.snapshot.reports[0].isRead)
        let secondVoice = try XCTUnwrap(PlaybackController.voices.first { $0.identifier != voice.voiceID && $0.language == "en-US" })
        let other = AgentProfile(id: AgentIdentity(source: "acceptance", accountScope: "isolated", stableAgentID: "b"), name: agent.name,
            voice: VoiceProfile(voiceID: secondVoice.identifier, language: secondVoice.language))
        try store.save(other)
        let otherReport = Report(nativeID: "native-2", agent: other.id, text: "★ This is the second agent voice.", occurredAt: .now)
        try store.receive(otherReport, historical: false)
        let secondDeadline = Date().addingTimeInterval(30)
        while store.snapshot.reports[1].playback != .played && Date() < secondDeadline { try await Task.sleep(for: .milliseconds(100)) }
        XCTAssertEqual(store.snapshot.reports[1].playback, .played)
        XCTAssertNotEqual(store.snapshot.reports[0].actualVoice?.voiceID, store.snapshot.reports[1].actualVoice?.voiceID)
        print("SECOND_NATIVE_VOICE_OBSERVATION voice=\(secondVoice.identifier) same_display_name=pass")
        print("NATIVE_SPEECH_OBSERVATION voice=\(voice.voiceID) pause=pass skip=pass replay=pass didFinish=pass user_listening=unverified")
    }
}
