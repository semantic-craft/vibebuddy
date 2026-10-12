import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class ReadingPlaybackTests: XCTestCase {
    func fixture(language: ReadingLanguage = .original, configured: Bool = true) throws -> (InboxStore, URL) {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriReadingPlayback-\(UUID())")
        let store = try InboxStore(url:root.appendingPathComponent("inbox.json"))
        var profile = AgentProfile(id:AgentIdentity(source:"fixture",accountScope:"test",stableAgentID:"agent"),name:"模拟摘要验收",voice:try XCTUnwrap(PlaybackController.defaultVoice))
        var reading = ReadingSettings(); reading.summary = true; reading.language = language; profile.reading = reading
        try store.save(profile)
        if configured {
            var service = TextServiceSettings(); service.endpoint = "https://example.invalid/"; service.model = "simulated"
            try store.update { $0.textService = service }
        }
        var report = Report(nativeID:"report",agent:profile.id,text:"★ 这是原文。实际服务尚未验证，不能把回报收到当作任务完成。",occurredAt:.now)
        report.requirementContext = "First requirement from fixture"
        try store.receive(report,historical:false)
        return (store,root)
    }
    func wait(_ condition: @escaping () -> Bool) async throws {
        let deadline = Date().addingTimeInterval(3)
        while !condition() && Date() < deadline { try await Task.sleep(for:.milliseconds(20)) }
        XCTAssertTrue(condition())
    }
    func testFailurePreservesOriginalWithoutCreatingSummary() async throws {
        let (store,root) = try fixture(); defer { try? FileManager.default.removeItem(at:root) }
        let player = PlaybackController(store:store,processText: { _,_,_,context in
            XCTAssertEqual(context, "First requirement from fixture")
            try await Task.sleep(for:.milliseconds(150)); throw TextProcessingFailure.network
        })
        player.togglePause(); player.togglePause() // Pause while async text processing is in flight.
        try await wait { store.snapshot.queue.first?.preparedText != nil }
        XCTAssertEqual(store.snapshot.queue.first?.preparedText,store.snapshot.reports.first?.text)
        XCTAssertNil(store.snapshot.reports.first?.summary)
        XCTAssertNotNil(store.snapshot.reports.first?.textFailure)
        XCTAssertTrue(store.snapshot.paused); player.stopAll()
    }
    func testUnconfiguredSummaryFallsBackWithoutSendingText() async throws {
        let (store,root) = try fixture(configured:false); defer { try? FileManager.default.removeItem(at:root) }
        let player = PlaybackController(store:store,processText: { _,_,_,_ in XCTFail("Unconfigured service must not send"); throw TextProcessingFailure.network })
        player.togglePause(); player.togglePause()
        try await wait { store.snapshot.queue.first?.preparedText != nil }
        XCTAssertNil(store.snapshot.reports.first?.summary)
        XCTAssertEqual(store.snapshot.queue.first?.preparedText,store.snapshot.reports.first?.text)
        player.stopAll()
    }
    func testSkipRejectsLateGeneration() async throws {
        let (store,root) = try fixture(); defer { try? FileManager.default.removeItem(at:root) }
        let player = PlaybackController(store:store,processText: { _,reading,_,_ in
            // Simulates a transport that does not stop promptly on cancellation.
            try? await Task.sleep(for:.milliseconds(150))
            return ProcessedText(text:"Late simulated summary",settings:reading,model:"fixture")
        })
        player.togglePause(); player.skip()
        try await Task.sleep(for:.milliseconds(200))
        XCTAssertEqual(store.snapshot.reports.first?.playback,.skipped)
        XCTAssertTrue(store.snapshot.queue.isEmpty); XCTAssertNil(store.snapshot.reports.first?.summary)
    }
    func testLanguageMismatchFailsWithoutChangingVoice() async throws {
        let (store,root) = try fixture(language:.ja); defer { try? FileManager.default.removeItem(at:root) }
        let voice = store.snapshot.queue.first?.voice
        let player = PlaybackController(store:store,processText: { _,_,_,_ in XCTFail("Incompatible voice must not send text"); throw TextProcessingFailure.network })
        player.togglePause()
        XCTAssertEqual(store.snapshot.reports.first?.playback,.failed)
        XCTAssertEqual(store.snapshot.agents.first?.voice,voice)
        XCTAssertNil(store.snapshot.reports.first?.actualVoice)
    }
    func testSimulatedSummaryNativePlayback() async throws {
        guard ProcessInfo.processInfo.environment["SONORI_SUMMARY_AUDIO"] == "1" else { throw XCTSkip("Opt-in audible simulated model output") }
        let (store,root) = try fixture(); defer { try? FileManager.default.removeItem(at:root) }
        let player = PlaybackController(store:store,processText: { _,reading,_,_ in
            ProcessedText(text:"这是模拟摘要。真实模型服务尚未验证。",settings:reading,model:"simulated")
        })
        player.togglePause(); player.togglePause()
        try await wait { store.snapshot.queue.first?.preparedText != nil }
        let restored = try InboxStore(url:root.appendingPathComponent("inbox.json"))
        let resumed = PlaybackController(store:restored,processText: { _,_,_,_ in XCTFail("Prepared text must survive restart without a second request"); throw TextProcessingFailure.network })
        resumed.togglePause()
        let deadline = Date().addingTimeInterval(35)
        while restored.snapshot.reports.first?.playback != .played && Date() < deadline { try await Task.sleep(for:.milliseconds(100)) }
        XCTAssertEqual(restored.snapshot.reports.first?.playback,.played)
        XCTAssertNotEqual(store.snapshot.reports.first?.text,store.snapshot.reports.first?.summary)
        XCTAssertFalse(try XCTUnwrap(store.snapshot.reports.first).isRead)
        print("SUMMARY_NATIVE_PLAYBACK simulated_model=true native_didFinish=true restart_prepared_text=true user_listening=unverified")
    }
}
