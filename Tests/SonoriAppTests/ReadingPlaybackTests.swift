import XCTest
import SonoriAudio
import SonoriCore
@testable import SonoriApp

/// What cloud synthesis was asked to say; no audio is produced or played.
private actor SpokenTexts {
    var texts: [String] = []
    func record(_ text: String) { texts.append(text) }
}
private struct RecordingSynth: SpeechSynthesizer {
    let spoken: SpokenTexts
    func synthesize(_ text: String, apiKey: String) async throws -> Data { await spoken.record(text); return Data([1]) }
}
@MainActor private final class FinishingAudio: SpeechAudioPlayer {
    var onCompletion: ((Bool) -> Void)?
    var volume: Float = 1
    var rate: Float = 1
    var isPlaying = false
    func play() -> Bool {
        isPlaying = true
        Task { @MainActor in self.isPlaying = false; self.onCompletion?(true) }
        return true
    }
    func pause() { isPlaying = false }
    func stop() { isPlaying = false }
}

@MainActor final class ReadingPlaybackTests: XCTestCase {
    private func recordingServices(_ spoken: SpokenTexts) throws -> VoiceServices {
        let keys = MemoryVoiceCredentials(); try keys.save("fixture-only", for: .gemini)
        return VoiceServices(credentials: keys, makeSynthesizer: { _ in RecordingSynth(spoken: spoken) })
    }
    func fixture(language: ReadingLanguage = .original, configured: Bool = true) throws -> (InboxStore, URL) {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriReadingPlayback-\(UUID())")
        let store = try InboxStore(url:root.appendingPathComponent("inbox.json"))
        try store.update { $0.paused = true }  // tests queue first and start with togglePause(); a fresh store listens since #236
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
        var style = ContentStyleConfiguration(); style.style = .detailed
        try store.contentStyle.save(style)
        let player = PlaybackController(store:store,processText: { _,reading,_,context in
            XCTAssertEqual(reading.contentStyle.style, .detailed)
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
    func testLanguageMismatchSaysSoInItsOwnVoiceThenFailsWithoutChangingVoice() async throws {
        let (store,root) = try fixture(language:.ja); defer { try? FileManager.default.removeItem(at:root) }
        let voice = store.snapshot.queue.first?.voice
        let synthesizer = StubSpeechSynthesizer()
        let player = PlaybackController(store:store,synthesizer:synthesizer,processText: { _,_,_,_ in XCTFail("Incompatible voice must not send text"); throw TextProcessingFailure.network })
        player.togglePause()
        // Not silent: the speaker's own Chinese voice says the report was not read, and why.
        let notice = try XCTUnwrap(synthesizer.submitted.first)
        XCTAssertEqual(notice.speechString, "模拟摘要验收的回报没有播出：朗读语言和音色对不上。")
        synthesizer.emitStart(notice); synthesizer.emitFinish(notice)
        try await wait { store.snapshot.reports.first?.playback == .failed }
        XCTAssertEqual(synthesizer.submitted.count, 1)
        XCTAssertEqual(store.snapshot.agents.first?.voice,voice)
        // The panel can name the report and the reason, and offer 「重试」 on it (#307); pausing starts a new lifecycle.
        XCTAssertEqual(player.lastFailure, PlaybackFailure(reportID: try XCTUnwrap(store.snapshot.reports.first?.id), message: "朗读语言与指定音色不兼容；请在声音设置选择兼容音色，未自动替换。"))
        player.togglePause()
        XCTAssertNil(player.lastFailure)
        XCTAssertNil(store.snapshot.reports.first?.actualVoice)
    }
    func testSpokenPrefixIsThePrefixPhraseElseTheSpeakerName() throws {
        let identity = AgentIdentity(source: "deepseek-harness", accountScope: "fixture", stableAgentID: "bot")
        let profile = AgentProfile(id: identity, name: "Sonori", voice: VoiceProfile(voiceID: "Aoede", language: "ja-JP", provider: "gemini"))
        var job = SpeechJob(report: Report(nativeID: "one", agent: identity, text: "変更しました。", occurredAt: .now), profile: profile)
        XCTAssertEqual(SpeechPlan.spokenText("変更しました。", job: job), "Sonoriから、変更しました。との通知です。", "the platform is not read out")
        job.source = nil
        XCTAssertEqual(SpeechPlan.spokenText("変更しました。", job: job), "Sonoriから、変更しました。との通知です。")
        job.voice.language = "zh-CN"
        XCTAssertEqual(SpeechPlan.spokenText("改好了。", job: job), "Sonori。改好了。", "no prefix phrase: the name, as before")
        job.prefix = "小 X 报告"
        XCTAssertEqual(SpeechPlan.spokenText("改好了。", job: job), "小 X 报告。改好了。")
        job.phase = .started
        XCTAssertEqual(SpeechPlan.spokenText("收到。", job: job), "小 X 报告。收到。")
        job.introduction = "我是Sonori。"
        XCTAssertEqual(SpeechPlan.spokenText("收到。", job: job), "我是Sonori。收到。", "the introduction replaces the prefix")
        job.prefix = ""; job.introduction = nil; job.phase = nil
        XCTAssertEqual(SpeechPlan.spokenText("改好了。", job: job), "Sonori。改好了。", "an empty prefix reads the name")
    }
    func testAnnounceSampleFollowsTheRules() {
        let speaker = AgentProfile(id: .projectSpeaker("claude-code", project: "p"), name: "Claude Code · sonori", voice: AgentProfile.defaultSystemVoice)
        var preferences = AnnouncementPreferences(); preferences.prefixMode = .platformProject
        XCTAssertEqual(AnnounceSettingsView.sampleLine(speaker: speaker, preferences: preferences, turnStart: true),
                       "「我是Claude Code · sonori。收到，开始处理。」…… 「Claude Code，sonori 项目。PR 232 已合并，分支已删。」")
        preferences.introducesSessions = false
        XCTAssertEqual(AnnounceSettingsView.sampleLine(speaker: speaker, preferences: preferences, turnStart: false),
                       "「Claude Code，sonori 项目。PR 232 已合并，分支已删。」")
    }
    func testNewSourceVoicePreferenceDoesNotClaimAnUnconfiguredService() async throws {
        let (store, root) = try fixture()
        defer { try? FileManager.default.removeItem(at: root) }
        let services = VoiceServices(credentials: MemoryVoiceCredentials())
        let player = PlaybackController(store: store, services: services)
        XCTAssertTrue(services.configured.isEmpty)
        XCTAssertEqual(store.preferredNewSourceVoice?()?.voiceID, "Aoede")
        try await services.save("fixture", provider: .grok)
        XCTAssertEqual(store.preferredNewSourceVoice?()?.voiceID, "eve")
        try await services.save("fixture", provider: .gemini)
        XCTAssertEqual(store.preferredNewSourceVoice?()?.voiceID, "Aoede")
        XCTAssertEqual(store.preferredNewSourceVoice?()?.language, "ja-JP")
        withExtendedLifetime(player) {}
    }
    func testChinesePreparedAndOriginalNeverReachJapaneseTTS() async throws {
        for prepared in [false, true] {
            let (store, root) = try fixture()
            defer { try? FileManager.default.removeItem(at: root) }
            try store.update { state in
                state.queue[0].voice = VoiceProfile(voiceID: "Aoede", language: "ja-JP", provider: "gemini")
                state.queue[0].reading = ReadingSettings()
                if prepared { state.queue[0].preparedText = "这是错误的中文译文。" }
            }
            let spoken = SpokenTexts()
            let player = PlaybackController(store: store, services: try recordingServices(spoken), makeAudioPlayer: { _ in FinishingAudio() }, processText: { _, _, _, _ in
                XCTFail("Original/prepared payload should be checked directly"); throw TextProcessingFailure.network
            })
            player.togglePause()
            try await wait { store.snapshot.reports.first?.playback == .failed }
            XCTAssertTrue(store.snapshot.reports.first?.failure?.contains("非日语") == true)
            XCTAssertNil(store.snapshot.reports.first?.actualVoice)
            // Only Sonori's own Japanese line reaches the Japanese voice, never the Chinese text.
            let texts = await spoken.texts
            XCTAssertEqual(texts, ["模拟摘要验收の報告は読み上げませんでした。読み上げの言語が音声と合っていません。"])
        }
    }
    func testJapaneseSummaryWithProductNamesReachesJapaneseVoice() async throws {
        for text in ["GitHub Actions、CI、PR、API、Swift、Codex の設定を更新しました。", "Sonori 0.12.0 build 30、公開済み。"] {
            let (store, root) = try fixture(language: .ja)
            defer { try? FileManager.default.removeItem(at: root) }
            try store.update { $0.queue[0].voice = VoiceProfile(voiceID: "Aoede", language: "ja-JP", provider: "gemini") }
            let spoken = SpokenTexts()
            let player = PlaybackController(store: store, services: try recordingServices(spoken), makeAudioPlayer: { _ in FinishingAudio() },
                processText: { _, reading, _, _ in
                    let data = try JSONSerialization.data(withJSONObject: ["choices": [["finish_reason": "stop", "message": ["role": "assistant", "content": text]]]])
                    return try ReportTextService.decode(data, reading: reading, model: "fixture")
                })
            player.togglePause()
            try await wait { store.snapshot.reports.first?.playback == .played || store.snapshot.reports.first?.playback == .failed }
            XCTAssertEqual(store.snapshot.reports.first?.playback, .played)
            XCTAssertEqual(store.snapshot.reports.first?.summary, text)
            let texts = await spoken.texts
            XCTAssertTrue(texts.contains { $0.contains(text) }, "The unchanged Japanese summary must reach synthesis, not a refusal notice")
        }
    }

    func testFailedJapaneseSummarySaysSoInsteadOfStayingSilent() async throws {
        let (store, root) = try fixture(language: .ja); defer { try? FileManager.default.removeItem(at: root) }
        try store.update { $0.queue[0].voice = VoiceProfile(voiceID: "Aoede", language: "ja-JP", provider: "gemini") }
        let spoken = SpokenTexts()
        let player = PlaybackController(store: store, services: try recordingServices(spoken), makeAudioPlayer: { _ in FinishingAudio() },
                                        processText: { _, _, _, _ in throw TextProcessingFailure.network })
        player.togglePause()
        try await wait { store.snapshot.reports.first?.playback == .failed }
        let texts = await spoken.texts
        XCTAssertEqual(texts, ["模拟摘要验收の報告は読み上げませんでした。要約か翻訳ができませんでした。"])
        XCTAssertEqual(store.snapshot.reports.first?.failure, TextProcessingFailure.network.message, "the reason stays the service's")
        XCTAssertNil(store.snapshot.reports.first?.summary)
        XCTAssertNil(store.snapshot.reports.first?.actualVoice, "the report itself was never started")
    }
    func testSimulatedSummaryNativePlayback() async throws {
        guard ProcessInfo.processInfo.environment["SONORI_SUMMARY_AUDIO"] == "1" else { throw XCTSkip("Opt-in audible simulated model output") }
        let (store,root) = try fixture(); defer { try? FileManager.default.removeItem(at:root) }
        let player = PlaybackController(store:store,processText: { _,reading,_,_ in
            ProcessedText(text:"这是模拟摘要。真实模型服务尚未验证。",settings:reading,model:"simulated")
        })
        player.togglePause(); player.togglePause()
        try await wait { store.snapshot.queue.first?.preparedText != nil }
        let deadline = Date().addingTimeInterval(35)
        while store.snapshot.reports.first?.playback != .played && Date() < deadline { try await Task.sleep(for:.milliseconds(100)) }
        XCTAssertEqual(store.snapshot.reports.first?.playback,.played)
        XCTAssertNotEqual(store.snapshot.reports.first?.text,store.snapshot.reports.first?.summary)
        print("SUMMARY_NATIVE_PLAYBACK simulated_model=true native_didFinish=true user_listening=unverified")
    }
}
