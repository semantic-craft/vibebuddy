import XCTest
import Combine
import Security
import SonoriAudio
import SonoriCore
@testable import SonoriApp

private actor SynthesisCalls {
    var providers: [String] = []
    var keys: [String] = []
    var texts: [String] = []
    func record(_ provider: String, _ key: String, _ text: String) { providers.append(provider); keys.append(key); texts.append(text) }
}
/// Rate-limits the first N requests per provider (#133).
private actor RateLimitBudget {
    var remaining: [String: Int]
    init(_ remaining: [String: Int]) { self.remaining = remaining }
    func take(_ provider: String) -> Bool {
        guard let left = remaining[provider], left > 0 else { return false }
        remaining[provider] = left - 1; return true
    }
}
/// A manual clock for backoff tests; time only moves when the test says so.
@MainActor private final class ManualClock {
    var date = Date(timeIntervalSinceReferenceDate: 0)
}
private struct StubCloudSynth: SpeechSynthesizer {
    let provider: String
    let calls: SynthesisCalls
    var failures: Set<String> = []
    var delay = false
    var rateLimits: RateLimitBudget?
    func synthesize(_ text: String, apiKey: String) async throws -> Data {
        await calls.record(provider, apiKey, text)
        if delay { try? await Task.sleep(for: .milliseconds(150)) }
        if let rateLimits, await rateLimits.take(provider) { throw SpeechSynthesisFailure.rateLimited }
        if failures.contains(provider) { throw SpeechSynthesisFailure.rejected }
        return Data([1, 2, 3])
    }
}
@MainActor private final class StubAudioPlayer: SpeechAudioPlayer {
    var onCompletion: ((Bool) -> Void)?
    var isPlaying = false { didSet { if oldValue && !isPlaying && !suppressCompletion { onCompletion?(!failed) } } }
    private var suppressCompletion = false
    var volume: Float = 1
    var rate: Float = 1
    var plays = 0
    var acceptsPlay = true
    var failed = false
    func play() -> Bool { plays += 1; isPlaying = acceptsPlay; return acceptsPlay }
    func pause() { suppressCompletion = true; isPlaying = false; suppressCompletion = false }
    func stop() { pause() }
}
@MainActor final class CloudPlaybackTests: XCTestCase {
    private func recordPhases(_ player: PlaybackController) -> (() -> [PlaybackPhase], AnyCancellable) {
        var phases: [PlaybackPhase] = []
        let token = player.$phase.sink { phase in if phases.last != phase { phases.append(phase) } }
        return ({ phases }, token)
    }
    private func assertSubsequence(_ expected: [PlaybackPhase], in actual: [PlaybackPhase], file: StaticString = #filePath, line: UInt = #line) {
        var index = actual.startIndex
        for phase in expected {
            guard let found = actual[index...].firstIndex(of: phase) else { return XCTFail("\(phase) missing in order from \(actual)", file: file, line: line) }
            index = actual.index(after: found)
        }
    }

    func testPhaseFollowsCloudReportFromSynthesisToPlaybackToIdle() async throws {
        let (store, root) = try fixture()
        defer { try? FileManager.default.removeItem(at: root) }
        let audio = StubAudioPlayer(), calls = SynthesisCalls()
        let player = PlaybackController(store: store, services: try service(calls: calls), makeAudioPlayer: { _ in audio })
        let (phases, token) = recordPhases(player); defer { token.cancel() }
        player.togglePause()
        try await wait { audio.isPlaying }
        XCTAssertEqual(player.phase, .playing(voice: "stub"))
        XCTAssertEqual(player.status, "播放中 · stub")
        audio.onCompletion?(true)
        try await wait { store.snapshot.reports[0].playback == .played }
        try await wait { player.phase == .idle }
        assertSubsequence([.synthesizing(provider: "openai"), .playing(voice: "stub"), .idle], in: phases())
    }

    func testPhasePreparesSummaryBeforeSynthesis() async throws {
        let (store, root) = try fixture()
        defer { try? FileManager.default.removeItem(at: root) }
        try store.update { state in
            var reading = ReadingSettings(); reading.summary = true
            state.queue[0].reading = reading
            var service = TextServiceSettings(); service.model = "fixture"; service.endpoint = "https://example.invalid"
            state.queue[0].textService = service
        }
        let audio = StubAudioPlayer(), calls = SynthesisCalls()
        let player = PlaybackController(store: store, services: try service(calls: calls), makeAudioPlayer: { _ in audio }, processText: { text, settings, _, _ in
            ProcessedText(text: "摘要：" + text, settings: settings, model: "fixture")
        })
        let (phases, token) = recordPhases(player); defer { token.cancel() }
        player.togglePause()
        try await wait { audio.isPlaying }
        assertSubsequence([.preparing, .synthesizing(provider: "openai"), .playing(voice: "stub")], in: phases())
        player.stopAll()
    }

    func testPauseShowsPausedAndResumeRestoresPlayingPhase() async throws {
        let (store, root) = try fixture()
        defer { try? FileManager.default.removeItem(at: root) }
        let audio = StubAudioPlayer(), calls = SynthesisCalls()
        let player = PlaybackController(store: store, services: try service(calls: calls), makeAudioPlayer: { _ in audio })
        player.togglePause()
        try await wait { audio.isPlaying }
        player.togglePause()
        XCTAssertEqual(player.phase, .paused)
        XCTAssertEqual(player.status, "已暂停")
        player.togglePause()
        XCTAssertEqual(player.phase, .playing(voice: "stub"))
        try await wait { audio.isPlaying }
        audio.onCompletion?(true)
        try await wait { player.phase == .idle }
    }

    // MARK: Rate-limit backoff (#133)

    private func backoffPlayer(_ store: InboxStore, calls: SynthesisCalls, audio: StubAudioPlayer, limits: [String: Int],
                               failures: Set<String> = [], clock: ManualClock) throws -> PlaybackController {
        PlaybackController(store: store, services: try service(calls: calls, failures: failures, rateLimits: RateLimitBudget(limits)),
                           makeAudioPlayer: { _ in audio }, retryDelay: { 2.5 }, now: { clock.date },
                           sleep: { _ in try await Task.sleep(for: .milliseconds(5)) })
    }

    func testRateLimitRetriesSameVoiceOnceThenPlaysWithoutFallback() async throws {
        let (store, root) = try fixture(fallback: true); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer(), clock = ManualClock()
        let player = try backoffPlayer(store, calls: calls, audio: audio, limits: ["openai": 1], clock: clock)
        let (phases, token) = recordPhases(player); defer { token.cancel() }
        player.togglePause()
        try await wait { if case .backingOff = player.phase { true } else { false } }
        XCTAssertEqual(player.phase, .backingOff(provider: "openai", retryAt: clock.date.addingTimeInterval(2.5)))
        XCTAssertEqual(player.phase.statusText(now: clock.date), "OpenAI 限流 · 3 秒后重试")
        XCTAssertEqual(player.phase.capsuleNote(now: clock.date.addingTimeInterval(1)), "2 秒后重试")
        let early = await calls.providers; XCTAssertEqual(early, ["openai"], "No retry before the delay elapses")
        clock.date.addTimeInterval(2.5)
        try await wait { audio.isPlaying }
        let providers = await calls.providers
        XCTAssertEqual(providers, ["openai", "openai"])
        XCTAssertEqual(store.snapshot.reports[0].actualVoice?.provider, "openai")
        XCTAssertNil(store.snapshot.reports[0].voiceFallback)
        XCTAssertNil(player.fallbackNotice)
        assertSubsequence([.synthesizing(provider: "openai"), .backingOff(provider: "openai", retryAt: Date(timeIntervalSinceReferenceDate: 2.5)),
                           .synthesizing(provider: "openai"), .playing(voice: "stub")], in: phases())
        player.stopAll()
    }

    func testRateLimitTwiceFallsBackToEdgeAndNamesTheReason() async throws {
        let (store, root) = try fixture(fallback: true); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer(), clock = ManualClock()
        let player = try backoffPlayer(store, calls: calls, audio: audio, limits: ["openai": 2], clock: clock)
        player.togglePause()
        try await wait { if case .backingOff = player.phase { true } else { false } }
        clock.date.addTimeInterval(3)
        try await wait { audio.isPlaying }
        let providers = await calls.providers
        XCTAssertEqual(providers, ["openai", "openai", "edgeTTS"], "Exactly one backoff, then the existing fallback")
        XCTAssertEqual(store.snapshot.reports[0].actualVoice?.provider, "edgeTTS")
        XCTAssertTrue(store.snapshot.reports[0].voiceFallback?.contains("OpenAI 限流") == true)
        XCTAssertTrue(player.fallbackNotice?.contains("OpenAI 限流") == true)
        player.stopAll()
    }

    func testRateLimitTwiceWithoutFallbackFailsWithoutSwitchingVoice() async throws {
        let (store, root) = try fixture(fallback: false); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer(), clock = ManualClock()
        let player = try backoffPlayer(store, calls: calls, audio: audio, limits: ["openai": 2], clock: clock)
        player.togglePause()
        try await wait { if case .backingOff = player.phase { true } else { false } }
        clock.date.addTimeInterval(3)
        try await wait { store.snapshot.reports[0].playback == .failed }
        let providers = await calls.providers
        XCTAssertEqual(providers, ["openai", "openai"])
        XCTAssertTrue(store.snapshot.reports[0].failure?.contains("OpenAI 限流") == true)
        XCTAssertEqual(audio.plays, 0)
    }

    func testNonRateLimitFailureDoesNotBackOff() async throws {
        let (store, root) = try fixture(fallback: false); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer(), clock = ManualClock()
        let player = try backoffPlayer(store, calls: calls, audio: audio, limits: [:], failures: ["openai"], clock: clock)
        let (phases, token) = recordPhases(player); defer { token.cancel() }
        player.togglePause()
        try await wait { store.snapshot.reports[0].playback == .failed }
        let providers = await calls.providers
        XCTAssertEqual(providers, ["openai"])
        XCTAssertFalse(phases().contains { if case .backingOff = $0 { true } else { false } })
    }

    func testSkipDuringBackoffEndsWaitAndLateResultNeverSpeaks() async throws {
        let (store, root) = try fixture(fallback: true); defer { try? FileManager.default.removeItem(at: root) }
        try store.receive(Report(nativeID: "next", agent: store.snapshot.agents[0].id, text: "★ next", occurredAt: .now), historical: false)
        let calls = SynthesisCalls(), audio = StubAudioPlayer(), clock = ManualClock()
        let player = try backoffPlayer(store, calls: calls, audio: audio, limits: ["openai": 1], clock: clock)
        player.togglePause()
        try await wait { if case .backingOff = player.phase { true } else { false } }
        let skipped = store.snapshot.reports.first { $0.text == "★ 固定测试正文" }!.id
        player.skip()
        try await wait { audio.isPlaying }
        clock.date.addTimeInterval(10)
        try await Task.sleep(for: .milliseconds(60))
        XCTAssertEqual(store.snapshot.reports.first { $0.id == skipped }?.playback, .skipped)
        XCTAssertEqual(audio.plays, 1, "Only the next report speaks")
        XCTAssertEqual(player.current?.reportID, store.snapshot.reports.first { $0.text == "★ next" }?.id)
        player.stopAll()
    }

    func testPauseDuringBackoffRetriesOnlyAfterResume() async throws {
        let (store, root) = try fixture(fallback: true); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer(), clock = ManualClock()
        let player = try backoffPlayer(store, calls: calls, audio: audio, limits: ["openai": 1], clock: clock)
        player.togglePause()
        try await wait { if case .backingOff = player.phase { true } else { false } }
        player.togglePause()
        XCTAssertEqual(player.phase, .paused)
        clock.date.addTimeInterval(10)
        try await Task.sleep(for: .milliseconds(60))
        let whilePaused = await calls.providers
        XCTAssertEqual(whilePaused, ["openai"], "Pause suspends the retry even after the delay elapses")
        XCTAssertEqual(audio.plays, 0)
        player.togglePause()
        try await wait { audio.isPlaying }
        let providers = await calls.providers
        XCTAssertEqual(providers, ["openai", "openai"])
        player.stopAll()
    }

    func testDoNotDisturbDuringBackoffRetriesButHoldsPlayback() async throws {
        let (store, root) = try fixture(fallback: true); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer(), clock = ManualClock()
        let player = try backoffPlayer(store, calls: calls, audio: audio, limits: ["openai": 1], clock: clock)
        player.togglePause()
        try await wait { if case .backingOff = player.phase { true } else { false } }
        player.doNotDisturb = true
        clock.date.addTimeInterval(3)
        try await wait { player.phase == .held }
        let providers = await calls.providers
        XCTAssertEqual(providers, ["openai", "openai"])
        XCTAssertEqual(audio.plays, 0)
        XCTAssertEqual(player.status, "勿扰中 · 已准备，等待朗读")
        player.doNotDisturb = false
        try await wait { audio.isPlaying }
        player.stopAll()
    }

    // MARK: Failure phase (#134)

    func testFailureEntersFailedPhaseWithReasonAndKeepsExistingMessage() async throws {
        let (store, root) = try fixture(fallback: false); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer(), clock = ManualClock()
        let player = try backoffPlayer(store, calls: calls, audio: audio, limits: [:], failures: ["openai"], clock: clock)
        player.togglePause()
        try await wait { store.snapshot.reports[0].playback == .failed }
        XCTAssertEqual(player.phase, .failed(provider: "openai", reason: .credentials))
        XCTAssertEqual(player.phase.statusText, "OpenAI 生成失败 · 凭据或配置有误")
        XCTAssertTrue(player.status.contains("未开启备用声音，未换声"), "The detailed notice is unchanged")
        XCTAssertNil(store.snapshot.reports[0].actualVoice, "No fallback rule changed")
        try await Task.sleep(for: .milliseconds(60))
        XCTAssertEqual(player.phase, .failed(provider: "openai", reason: .credentials), "Failure stays visible while idle")
    }

    func testNextReportLeavesFailedPhaseAndPlaysNormally() async throws {
        let (store, root) = try fixture(fallback: false); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer(), clock = ManualClock()
        let player = try backoffPlayer(store, calls: calls, audio: audio, limits: ["openai": 2], clock: clock)
        player.togglePause()
        try await wait { if case .backingOff = player.phase { true } else { false } }
        clock.date.addTimeInterval(3)
        try await wait { store.snapshot.reports[0].playback == .failed }
        XCTAssertEqual(player.phase, .failed(provider: "openai", reason: .rateLimited))
        let (phases, token) = recordPhases(player); defer { token.cancel() }
        try store.receive(Report(nativeID: "next", agent: store.snapshot.agents[0].id, text: "★ next", occurredAt: .now), historical: false)
        try await wait { audio.isPlaying }
        assertSubsequence([.failed(provider: "openai", reason: .rateLimited), .synthesizing(provider: "openai"), .playing(voice: "stub")], in: phases())
        player.stopAll()
    }

    func testCompletionDeliveredWhilePausedDoesNotReplayOnResume() async throws {
        let (store, root) = try fixture()
        defer { try? FileManager.default.removeItem(at: root) }
        let audio = StubAudioPlayer(), calls = SynthesisCalls()
        let player = PlaybackController(store: store, services: try service(calls: calls), makeAudioPlayer: { _ in audio })
        player.togglePause()
        try await wait { audio.isPlaying }
        player.togglePause()
        audio.onCompletion?(true)
        try await wait { store.snapshot.reports[0].playback == .played }
        player.togglePause()
        XCTAssertEqual(audio.plays, 1)
        XCTAssertNil(player.current)
    }

    func testResumeFailureNeverSwitchesVoiceAfterAudioStarted() async throws {
        let (store, root) = try fixture(fallback: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer()
        let player = PlaybackController(store: store, services: try service(calls: calls), makeAudioPlayer: { _ in audio })
        player.togglePause()
        try await wait { audio.isPlaying }
        player.togglePause()
        audio.acceptsPlay = false
        player.togglePause()
        try await wait { store.snapshot.reports[0].playback == .failed }
        XCTAssertEqual(store.snapshot.reports[0].actualVoice?.provider, "openai")
        let providers = await calls.providers
        XCTAssertEqual(providers, ["openai"])
        XCTAssertEqual(audio.plays, 2)
    }

    func testGrokAraJapanesePreviewAndPlaybackIgnoreLegacyChineseCatalog() async throws {
        for preview in [true, false] {
            for prepared in [false, true] {
                let (store, root) = try fixture(provider: "grok")
                defer { try? FileManager.default.removeItem(at: root) }
                let japanese = "在庫の計算が完了しました。確認をお願いします。"
                var reading = ReadingSettings(); reading.language = .ja; reading.summary = true
                let catalog = LineupVoice(provider: "grok", voiceID: "ara", name: "Ara", language: "zh-CN")
                try store.update { state in
                    state.agents[0].reading = reading
                    state.agents[0].catalogVoice = catalog
                    state.queue[0].reading = reading
                    state.queue[0].catalogVoice = catalog
                    var service = TextServiceSettings(); service.model = "fixture"; service.endpoint = "https://example.invalid"
                    state.queue[0].textService = service
                    if prepared { state.queue[0].preparedText = japanese }
                }
                if !preview {
                    // A subsequent UI language edit must not change the queued target.
                    try store.update { $0.agents[0].reading?.language = .en }
                }
                let saved = store.snapshot.agents[0]
                let calls = SynthesisCalls(), audio = StubAudioPlayer()
                let keys = MemoryVoiceCredentials(); try keys.save("fixture", for: .grok)
                let services = VoiceServices(credentials: keys, makeSynthesizer: { config in
                    XCTAssertEqual(config.provider, .grok)
                    XCTAssertEqual(config.voice, "ara")
                    XCTAssertEqual(config.language, .japanese)
                    return StubCloudSynth(provider: "grok", calls: calls)
                })
                let player = PlaybackController(store: store, services: services, makeAudioPlayer: { _ in audio }, processText: { _, settings, _, _ in
                    XCTAssertFalse(prepared)
                    XCTAssertEqual(settings.language, .ja)
                    return ProcessedText(text: japanese, settings: settings, model: "fixture")
                })
                if preview { try store.removePending(except: nil); XCTAssertTrue(player.preview(saved)) }
                else { player.togglePause() }
                try await wait { audio.isPlaying }
                let texts = await calls.texts
                XCTAssertEqual(texts.count, 1)
                XCTAssertTrue(texts.first?.contains(preview ? "音声サンプル" : japanese) == true)
                if !preview {
                    XCTAssertEqual(store.snapshot.reports[0].actualVoice?.voiceID, "ara")
                    XCTAssertEqual(store.snapshot.reports[0].actualVoice?.language, "ja-JP")
                }
                XCTAssertEqual(store.snapshot.agents[0].voice, saved.voice)
                XCTAssertEqual(store.snapshot.agents[0].catalogVoice, saved.catalogVoice)
                XCTAssertEqual(store.snapshot.agents[0].reading, saved.reading)
                player.stopAll()
            }
        }
    }

    func testGrokJapaneseRejectsChinesePreparedTextBeforeSynthesis() async throws {
        let (store, root) = try fixture(provider: "grok")
        defer { try? FileManager.default.removeItem(at: root) }
        try store.update { state in
            var reading = ReadingSettings(); reading.language = .ja
            state.queue[0].reading = reading
            state.queue[0].catalogVoice = LineupVoice(provider: "grok", voiceID: "ara", name: "Ara", language: "zh-CN")
            state.queue[0].preparedText = "这是中文，不是所要求的日文翻译。"
        }
        let services = VoiceServices(credentials: MemoryVoiceCredentials(), makeSynthesizer: { _ in
            XCTFail("Wrong-language output must never reach Grok"); return nil
        })
        let player = PlaybackController(store: store, services: services)
        player.togglePause()
        try await wait { store.snapshot.reports[0].playback == .failed }
        XCTAssertTrue(store.snapshot.reports[0].failure?.contains("非日语") == true)
        XCTAssertNil(store.snapshot.reports[0].actualVoice)
    }

    func testDevelopmentGrokCredentialIsInjectedWithoutFallbackOrPersistence() async throws {
        let fallback = MemoryVoiceCredentials()
        try fallback.save("stub-personal", for: .grok)
        let missing = DevelopmentVoiceCredentials(environment: [:], fallback: fallback)
        let missingKey = try await missing.read(.grok)
        XCTAssertNil(missingKey)
        let credentials = DevelopmentVoiceCredentials(environment: ["XAI_API_KEY": "stub-development"], fallback: fallback)
        do { try await credentials.save("replacement", for: .grok); XCTFail("must reject managed key") } catch {}
        do { try await credentials.remove(.grok); XCTFail("must reject managed key") } catch {}
        let fallbackKey = try await fallback.read(.grok)
        XCTAssertEqual(fallbackKey, "stub-personal")
        let calls = SynthesisCalls()
        let services = VoiceServices(credentials: credentials, makeSynthesizer: { config in
            XCTAssertEqual(config.voice, "helix")
            return StubCloudSynth(provider: config.provider.rawValue, calls: calls)
        })
        // Refresh is fire-and-forget (#156); await the results before asserting.
        await services.refreshNow()
        XCTAssertTrue(services.isEnvironmentManaged(.grok))
        XCTAssertTrue(services.available("grok"))
        _ = try await services.synthesize("测试", voice: VoiceProfile(voiceID: "helix", language: "zh-CN", provider: "grok"), settings: VoiceProviderSettings())
        let keys = await calls.keys
        XCTAssertEqual(keys, ["stub-development"])
    }
    func fixture(fallback: Bool = false, provider: String = "openai") throws -> (InboxStore, URL) {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriM3-\(UUID())")
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        try store.update { $0.paused = true }  // tests queue first and start with togglePause(); a fresh store listens since #236
        let profile = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "stub", stableAgentID: "a"), name: "Stub", voice: VoiceProfile(voiceID: "stub", language: "zh-CN", provider: provider, allowsFallback: fallback))
        try store.save(profile)
        try store.receive(Report(nativeID: "r", agent: profile.id, text: "★ 固定测试正文", occurredAt: .now), historical: false)
        return (store, root)
    }
    func wait(_ condition: @escaping () -> Bool) async throws {
        for _ in 0..<100 { if condition() { return }; try await Task.sleep(for: .milliseconds(20)) }
        XCTFail("Timed out")
    }
    private func service(calls: SynthesisCalls, failures: Set<String> = [], delay: Bool = false, rateLimits: RateLimitBudget? = nil) throws -> VoiceServices {
        let keys = MemoryVoiceCredentials()
        for provider in VoiceServices.providers where provider.requiresApiKey { try keys.save("stub-\(provider.rawValue)", for: provider) }
        return VoiceServices(credentials: keys, confirmEdge: { true }, makeSynthesizer: { configuration in
            StubCloudSynth(provider: configuration.provider.rawValue, calls: calls, failures: failures, delay: delay, rateLimits: rateLimits)
        })
    }
    func testEdgeCancellationSendsNothingAndConsentIsReused() async throws {
        let calls = SynthesisCalls()
        var prompts = 0
        let services = VoiceServices(credentials: MemoryVoiceCredentials(), confirmEdge: { prompts += 1; return prompts > 1 }, makeSynthesizer: {
            StubCloudSynth(provider: $0.provider.rawValue, calls: calls)
        })
        let voice = VoiceProfile(voiceID: "stub", language: "zh-CN", provider: "edgeTTS")
        do {
            _ = try await services.synthesize("private", voice: voice, settings: VoiceProviderSettings())
            XCTFail("Consent required")
        } catch is CancellationError {} catch { XCTFail("Unexpected error") }
        let deniedCalls = await calls.texts
        XCTAssertTrue(deniedCalls.isEmpty)
        _ = try await services.synthesize("approved", voice: voice, settings: VoiceProviderSettings())
        _ = try await services.synthesize("approved again", voice: voice, settings: VoiceProviderSettings())
        XCTAssertEqual(prompts, 2)
        let texts = await calls.texts
        XCTAssertEqual(texts, ["approved", "approved again"])
    }
    func testNoFallbackOnFailureAndNoSystemSpeech() async throws {
        let (store, root) = try fixture(); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, services: try service(calls: calls, failures: ["openai"]))
        player.togglePause()
        try await wait { store.snapshot.reports[0].playback == .failed }
        XCTAssertTrue(store.snapshot.reports[0].failure?.contains("未开启备用") == true)
        XCTAssertNil(store.snapshot.reports[0].actualVoice); XCTAssertTrue(speech.submitted.isEmpty)
        let providers = await calls.providers; XCTAssertEqual(providers, ["openai"])
    }
    func testOptedInFallbackRecordsActualEdgeAndPreservesUnreadAndBinding() async throws {
        let (store, root) = try fixture(fallback: true); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer()
        let player = PlaybackController(store: store, services: try service(calls: calls, failures: ["openai"]), makeAudioPlayer: { _ in audio })
        player.togglePause()
        try await wait { audio.isPlaying }
        XCTAssertEqual(store.snapshot.reports[0].actualVoice?.provider, "edgeTTS")
        XCTAssertEqual(store.snapshot.agents[0].voice.provider, "openai")
        XCTAssertTrue(player.isSpeaking)
        audio.isPlaying = false
        try await wait { store.snapshot.reports[0].playback == .played }
        XCTAssertTrue(store.snapshot.reports[0].voiceFallback?.contains("备用声音") == true)
        let keys = await calls.keys; XCTAssertEqual(keys, ["stub-openai", ""])
        let texts = await calls.texts
        XCTAssertEqual(texts, ["Stub。★ 固定测试正文", "Stub。★ 固定测试正文"])
    }
    func testFallbackReasonSurvivesInterruptionAndPlaybackFailure() async throws {
        let (store, root) = try fixture(fallback: true); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer()
        let player = PlaybackController(store: store, services: try service(calls: calls, failures: ["openai"]), makeAudioPlayer: { _ in audio })
        player.togglePause()
        try await wait { audio.isPlaying }
        XCTAssertEqual(store.snapshot.reports[0].actualVoice?.provider, "edgeTTS")
        XCTAssertTrue(store.snapshot.reports[0].voiceFallback?.contains("openai") == true)
        audio.failed = true; audio.isPlaying = false
        try await wait { store.snapshot.reports[0].playback == .failed }
        XCTAssertEqual(store.snapshot.reports[0].actualVoice?.provider, "edgeTTS")
        XCTAssertTrue(store.snapshot.reports[0].failure?.contains("解码失败") == true)
        XCTAssertTrue(store.snapshot.reports[0].voiceFallback?.contains("openai") == true, "the fallback reason outlives the playback failure")
    }
    func testEdgeFailureAlwaysSwitchesToSystemVoiceAndTellsTheUser() async throws {
        // Edge is the keyless tier: even without the per-voice fallback opt-in, a failure
        // must reach the built-in system voice so a user with no API key still hears it.
        let (store, root) = try fixture(fallback: false, provider: "edgeTTS"); defer { try? FileManager.default.removeItem(at: root) }
        try XCTSkipIf(SpeechPlan.systemFallbackVoice(language: "zh-CN") == nil, "No zh system voice on this Mac")
        let calls = SynthesisCalls(), speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, services: try service(calls: calls, failures: ["edgeTTS"]))
        player.togglePause()
        try await wait { !speech.submitted.isEmpty }
        let providers = await calls.providers; XCTAssertEqual(providers, ["edgeTTS"])
        XCTAssertTrue(player.fallbackNotice?.contains("Edge TTS 暂不可用，已改用系统声音") == true)
        XCTAssertEqual(store.snapshot.reports[0].actualVoice?.provider, "system")
        XCTAssertTrue(store.snapshot.reports[0].voiceFallback?.contains("Edge TTS") == true)
        XCTAssertEqual(store.snapshot.agents[0].voice.provider, "edgeTTS", "The chosen voice binding is kept")
        player.skip()
    }
    func testSystemFallbackPolicy() {
        XCTAssertTrue(SpeechPlan.usesSystemFallback(VoiceProfile(voiceID: "v", language: "zh-CN", provider: "edgeTTS", allowsFallback: false)))
        XCTAssertFalse(SpeechPlan.usesSystemFallback(VoiceProfile(voiceID: "v", language: "zh-CN", provider: "openai", allowsFallback: false)))
        XCTAssertTrue(SpeechPlan.usesSystemFallback(VoiceProfile(voiceID: "v", language: "zh-CN", provider: "openai", allowsFallback: true)))
        let edge = SpeechPlan.systemFallbackNote(voice: VoiceProfile(voiceID: "v", language: "zh-CN", provider: "edgeTTS"), failures: ["edgeTTS：网络"])
        XCTAssertEqual(edge, "Edge TTS 暂不可用，已改用系统声音朗读（edgeTTS：网络）")
    }
    func testReleaseDefaultCredentialsIgnoreEnvironmentWithoutDevelopmentBundle() {
        // No DevelopmentEnvironment.plist in the test bundle: keys come only from Keychain.
        XCTAssertTrue(VoiceServices.defaultCredentials(testHost: false) is KeychainVoiceCredentials)
        XCTAssertFalse(VoiceServices(credentials: MemoryVoiceCredentials()).isEnvironmentManaged(.grok))
    }
    /// `swift test` runs inside xctest, which the keychain ACL never lists: a default
    /// store reaching SecItem prompted for the login keychain password on every run.
    func testTestHostDefaultsToMemoryCredentials() {
        XCTAssertTrue(VerificationRuntime.isTestHost, "swift test and Xcode both run tests inside xctest")
        XCTAssertTrue(VoiceServices.defaultCredentials() is MemoryVoiceCredentials)
        XCTAssertTrue(VerificationRuntime.isTestHost(processName: "Sonori", environment: ["XCTestConfigurationFilePath": "/x"]))
        XCTAssertFalse(VerificationRuntime.isTestHost(processName: "Sonori", environment: ["PATH": "/usr/bin"]))
    }
    func testEdgeKeylessPauseDNDAndResumeDoNotLoseAudio() async throws {
        let (store, root) = try fixture(provider: "edgeTTS"); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer()
        let player = PlaybackController(store: store, services: try service(calls: calls, delay: true), makeAudioPlayer: { _ in audio })
        player.togglePause(); player.doNotDisturb = true
        try await Task.sleep(for: .milliseconds(220))
        XCTAssertFalse(audio.isPlaying); XCTAssertNil(store.snapshot.reports[0].actualVoice)
        player.doNotDisturb = false
        try await wait { audio.isPlaying }
        player.togglePause(); XCTAssertFalse(audio.isPlaying)
        player.togglePause() // Resume before the polling task observes the pause.
        try await wait { audio.plays == 2 }
        XCTAssertEqual(store.snapshot.reports[0].playback, .playing)
        player.skip(); XCTAssertFalse(audio.isPlaying)
        XCTAssertEqual(store.snapshot.reports[0].playback, .skipped)
    }
    func testPendingCountExcludesActiveAndClearKeepsItPlaying() async throws {
        let (store, root) = try fixture(); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer()
        let player = PlaybackController(store: store, services: try service(calls: calls), makeAudioPlayer: { _ in audio })
        XCTAssertEqual(player.pendingCount, 1)
        player.togglePause()
        try await wait { audio.isPlaying }
        XCTAssertEqual(player.pendingCount, 0)
        for index in 0..<2 {
            try store.receive(Report(nativeID: "pending-\(index)", agent: store.snapshot.agents[0].id, text: "待播", occurredAt: .now), historical: true)
            try store.enqueue(store.snapshot.reports.last!.id)
        }
        XCTAssertEqual(player.pendingCount, 2)
        let active = try XCTUnwrap(player.current)
        try store.removePending(except: active.id)
        XCTAssertEqual(player.pendingCount, 0)
        XCTAssertEqual(store.snapshot.queue.map(\.id), [active.id])
        XCTAssertTrue(audio.isPlaying)
        player.skip()
    }

    func testDeviceRefusingPlayDoesNotRecordAnActualVoiceOrFallback() async throws {
        let (store, root) = try fixture(); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer(); audio.acceptsPlay = false
        let player = PlaybackController(store: store, services: try service(calls: calls), makeAudioPlayer: { _ in audio })
        player.togglePause()
        try await wait { store.snapshot.reports[0].playback == .failed }
        XCTAssertNil(store.snapshot.reports[0].actualVoice)
        XCTAssertEqual(audio.plays, 1)
        let providers = await calls.providers; XCTAssertEqual(providers, ["openai"])
    }
    func testKoreanCatalogPreviewSendsKoreanToSynthesizer() async throws {
        for (provider, voiceID) in [("edgeTTS", "ko-KR-SunHiNeural"), ("edgeTTS", "ko-KR-InJoonNeural"), ("grok", "eve")] {
            let (store, root) = try fixture()
            defer { try? FileManager.default.removeItem(at: root) }
            try store.removePending(except: nil)
            var profile = store.snapshot.agents[0]
            // Match the drawer: the catalog binding overrides the old Chinese voice.
            profile.catalogVoice = LineupVoice(provider: provider, voiceID: voiceID, name: voiceID, language: "ko-KR")
            let calls = SynthesisCalls(), audio = StubAudioPlayer()
            let player = PlaybackController(store: store, services: try service(calls: calls), makeAudioPlayer: { _ in audio })
            player.preview(profile)
            try await wait { audio.isPlaying }
            let texts = await calls.texts
            let providers = await calls.providers
            XCTAssertEqual(texts, [VoiceLanguage.korean.readAloudPreview], voiceID)
            XCTAssertEqual(providers, [provider], voiceID)
            player.skip()
        }
    }
    func testPreviewCanPauseWhenTheReportQueueWasAlreadyPaused() async throws {
        let (store, root) = try fixture(); defer { try? FileManager.default.removeItem(at: root) }
        try store.removePending(except: nil)
        let calls = SynthesisCalls(), audio = StubAudioPlayer()
        let player = PlaybackController(store: store, services: try service(calls: calls), makeAudioPlayer: { _ in audio })
        player.preview(store.snapshot.agents[0])
        try await wait { audio.isPlaying }
        player.togglePause()
        try await Task.sleep(for: .milliseconds(160))
        XCTAssertFalse(audio.isPlaying)
        XCTAssertTrue(store.snapshot.paused)
        player.skip()
    }
    func testPreviewUsesInheritedProviderAndLanguageInsteadOfStoredLegacyVoice() async throws {
        let (store, root) = try fixture(); defer { try? FileManager.default.removeItem(at: root) }
        try store.removePending(except: nil)
        var defaults = PlatformDefaults()
        defaults.voice = VoiceProfile(voiceID: "fixture-grok", language: "ko-KR", provider: "grok")
        try store.update {
            $0.agents[0].overridesDefaults = false
            $0.sourcePreferences = SourcePreferences(); $0.sourcePreferences?.defaults = ["stub": defaults]
        }
        let calls = SynthesisCalls(), audio = StubAudioPlayer()
        let player = PlaybackController(store: store, services: try service(calls: calls), makeAudioPlayer: { _ in audio })
        XCTAssertTrue(player.preview(store.snapshot.agents[0]))
        try await wait { audio.isPlaying }
        let providers = await calls.providers, texts = await calls.texts
        XCTAssertEqual(providers, ["grok"])
        XCTAssertEqual(texts, [VoiceLanguage.korean.readAloudPreview])
        player.skip()
    }

    func testCloudPreviewPauseRemainsPausedUntilExplicitResume() async throws {
        let (store, root) = try fixture(); defer { try? FileManager.default.removeItem(at: root) }
        try store.removePending(except: nil)
        try store.update { $0.paused = false }
        let calls = SynthesisCalls(), audio = StubAudioPlayer()
        let player = PlaybackController(store: store, services: try service(calls: calls), makeAudioPlayer: { _ in audio })
        player.preview(store.snapshot.agents[0])
        try await wait { audio.isPlaying }
        player.togglePause()
        try await Task.sleep(for: .milliseconds(160))
        XCTAssertFalse(audio.isPlaying)
        XCTAssertFalse(player.isSpeaking)
        XCTAssertEqual(audio.plays, 1)
        player.togglePause()
        try await wait { audio.isPlaying }
        player.skip()
    }
    func testPauseWhileGeneratingPreviewHoldsAudio() async throws {
        let (store, root) = try fixture(); defer { try? FileManager.default.removeItem(at: root) }
        try store.removePending(except: nil)
        try store.update { $0.paused = false }
        let audio = StubAudioPlayer(), calls = SynthesisCalls()
        let player = PlaybackController(store: store, services: try service(calls: calls, delay: true), makeAudioPlayer: { _ in audio })
        player.preview(store.snapshot.agents[0]); player.togglePause()
        try await Task.sleep(for: .milliseconds(240))
        XCTAssertEqual(audio.plays, 0)
        player.togglePause()
        try await wait { audio.isPlaying }
        player.skip()
    }
    func testSkipRejectsLateCloudResult() async throws {
        let (store, root) = try fixture(); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), audio = StubAudioPlayer()
        let player = PlaybackController(store: store, services: try service(calls: calls, delay: true), makeAudioPlayer: { _ in audio })
        player.togglePause()
        try await Task.sleep(for: .milliseconds(30)); player.skip()
        try await Task.sleep(for: .milliseconds(220))
        XCTAssertEqual(audio.plays, 0); XCTAssertEqual(store.snapshot.reports[0].playback, .skipped)
        XCTAssertNil(store.snapshot.reports[0].actualVoice)
    }
    func testPausedPreviewDoesNotStartSystemFallbackUntilResume() async throws {
        let (store, root) = try fixture(fallback: true); defer { try? FileManager.default.removeItem(at: root) }
        try store.removePending(except: nil); try store.update { $0.paused = false }
        let calls = SynthesisCalls(), speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, services: try service(calls: calls, failures: ["openai", "edgeTTS"], delay: true))
        player.preview(store.snapshot.agents[0]); player.togglePause()
        try await Task.sleep(for: .milliseconds(400))
        XCTAssertTrue(speech.submitted.isEmpty)
        player.togglePause()
        try await wait { !speech.submitted.isEmpty }
        player.skip()
    }
    func testSkipDuringGenerationAdvancesToNextBotWithoutLatePlayback() async throws {
        let (store, root) = try fixture(); defer { try? FileManager.default.removeItem(at: root) }
        var other = store.snapshot.agents[0]
        other.id.accountScope = "other-account"; other.voice.voiceID = "other-voice"
        try store.save(other)
        try store.receive(Report(nativeID: "next", agent: other.id, text: "★ 另一位同名 bot", occurredAt: .now), historical: false)
        let calls = SynthesisCalls(), audio = StubAudioPlayer()
        let player = PlaybackController(store: store, services: try service(calls: calls, delay: true), makeAudioPlayer: { _ in audio })
        var announced: [String] = []
        player.onReportPlayback = { announced.append($0.reportID) }
        player.togglePause()
        try await Task.sleep(for: .milliseconds(30)); player.skip()
        try await wait { audio.isPlaying }
        XCTAssertEqual(store.snapshot.reports[0].playback, .skipped)
        XCTAssertNil(store.snapshot.reports[0].actualVoice)
        XCTAssertEqual(store.snapshot.reports[1].actualVoice?.voiceID, "other-voice")
        XCTAssertEqual(announced, [store.snapshot.reports[1].id])
        XCTAssertEqual(audio.plays, 1)
        player.skip()
        XCTAssertTrue(store.snapshot.queue.isEmpty)
    }
    func testCloudAndEdgeFailureUsesOptedInSystemOnly() async throws {
        let (store, root) = try fixture(fallback: true); defer { try? FileManager.default.removeItem(at: root) }
        let calls = SynthesisCalls(), speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, services: try service(calls: calls, failures: ["openai", "edgeTTS"]))
        player.togglePause()
        try await wait { !speech.submitted.isEmpty }
        XCTAssertEqual(store.snapshot.reports[0].actualVoice?.provider, "system")
        player.skip()
    }
    func testOldProviderRequestCannotOverwriteChangedCredentialOrRegionStatus() async throws {
        for rejects in [false, true] {
            for change in ["key", "disconnect", "region"] {
                let provider: VoiceProvider = change == "region" ? .qwen : .openai
                let calls = SynthesisCalls()
                let services = try service(calls: calls, failures: rejects ? [provider.rawValue] : [], delay: true)
                try await services.save("stub-old", provider: provider)
                let task = Task { try await services.synthesize("stub", voice: VoiceProfile(voiceID: "stub", language: "zh-CN", provider: provider.rawValue), settings: VoiceProviderSettings()) }
                try await Task.sleep(for: .milliseconds(30))
                switch change {
                case "key": try await services.save("stub-new", provider: provider)
                case "disconnect": try await services.disconnect(provider)
                default: services.routingChanged(provider)
                }
                let expected = services.statuses[provider]
                _ = try? await task.value
                XCTAssertEqual(services.statuses[provider], expected, "old response after \(change)")
            }
        }
    }
    func testEachProviderUsesItsOwnMemoryCredentialAndQwenRegion() async throws {
        let keys = MemoryVoiceCredentials(), calls = SynthesisCalls()
        let services = VoiceServices(credentials: keys, confirmEdge: { true }, makeSynthesizer: { config in
            if config.provider == .qwen { XCTAssertTrue(config.qwenUseIntl) }
            return StubCloudSynth(provider: config.provider.rawValue, calls: calls)
        })
        for provider in VoiceServices.providers {
            if provider.requiresApiKey { try await services.save("stub-\(provider.rawValue)", provider: provider) }
            var settings = VoiceProviderSettings(); settings.qwenUseIntl = true
            _ = try await services.synthesize("stub", voice: VoiceProfile(voiceID: "explicit", language: "ja-JP", provider: provider.rawValue), settings: settings)
            XCTAssertEqual(services.statuses[provider], .verified(at: nil))
        }
        let providers = await calls.providers, capturedKeys = await calls.keys
        XCTAssertEqual(providers, VoiceServices.providers.map(\.rawValue))
        XCTAssertEqual(capturedKeys, [""] + VoiceServices.providers.dropFirst().map { "stub-\($0.rawValue)" })
        try await services.disconnect(.openai)
        XCTAssertFalse(services.available("openai")); XCTAssertTrue(services.available("minimax"))
        XCTAssertFalse(VoiceServices.providers.contains(.deepseek))
        let names = VoiceServices.providers.map { KeychainVoiceCredentials.query($0)[kSecAttrService as String] as? String }
        XCTAssertEqual(Set(names).count, VoiceServices.providers.count)
    }
}

@MainActor final class VoiceStylePlaybackTests: XCTestCase {
    func testStyleWordingFollowsSpokenLanguageAndProvider() throws {
        let personas = PersonaLibraryLoader.bundled()
        let sweet = try XCTUnwrap(personas["coquettish"])
        var voice = VoiceProfile(voiceID: "Leda", language: "ja-JP", provider: "gemini")
        voice.style = "coquettish"
        var reading = ReadingSettings(); reading.summary = true
        XCTAssertEqual(PlaybackController.styleWording(for: voice, reading: reading, personas: personas), sweet.wording(.japanese))
        reading.language = .en
        XCTAssertEqual(PlaybackController.styleWording(for: voice, reading: reading, personas: personas), sweet.wording(.english))
        reading.summary = false
        XCTAssertNil(PlaybackController.styleWording(for: voice, reading: reading, personas: personas))
        XCTAssertEqual(PlaybackController.styledPreview(voice, personas: personas), sweet.previewLine(.japanese))
        let system = VoiceProfile(voiceID: "x", language: "zh-CN")
        var styledSystem = system; styledSystem.style = "sultry"
        XCTAssertEqual(PlaybackController.styledPreview(styledSystem, personas: personas), personas["sultry"]?.previewLine(.chinese))
    }
    func testSystemPersonaChangesPreviewProsodyAndSummaryWording() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("state.json"))
        let speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, services: VoiceServices(credentials: MemoryVoiceCredentials()))
        let voice = try XCTUnwrap(PlaybackController.voices.first { $0.language.hasPrefix("zh") })
        var profile = AgentProfile(id: OnboardingHookStatus.previewIdentity, name: "Fixture", voice: .init(voiceID: voice.identifier, language: voice.language))
        profile.overridesDefaults = true
        profile.voice.style = "sajiao"
        XCTAssertTrue(player.preview(profile))
        let utterance = try XCTUnwrap(speech.submitted.first)
        XCTAssertTrue(utterance.speechString.contains("快夸夸我"))
        XCTAssertGreaterThan(utterance.pitchMultiplier, 1)
        XCTAssertGreaterThan(utterance.rate, profile.voice.rate)
        var reading = ReadingSettings(); reading.summary = true
        XCTAssertNotNil(PlaybackController.styleWording(for: profile.voice, reading: reading, personas: PersonaLibraryLoader.bundled()))
        player.skip()
    }
    /// A queued job freezes the global persona of the moment, like its voice and reading.
    func testQueuedJobTakesTheGlobalPersonaUnlessTheSpeakerHasItsOwn() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriPersonaJob-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let profile = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "stub", stableAgentID: "a"), name: "Stub", voice: VoiceProfile(voiceID: "stub", language: "zh-CN", provider: "openai"))
        try store.save(profile)
        try store.receive(Report(nativeID: "r1", agent: profile.id, text: "★ 第一条", occurredAt: .now), historical: false)
        try store.setPersona("sajiao")
        try store.receive(Report(nativeID: "r2", agent: store.snapshot.agents[0].id, text: "★ 第二条", occurredAt: .now), historical: false)
        XCTAssertEqual(store.snapshot.queue.last?.voice.style, "sajiao")
        XCTAssertNil(store.snapshot.queue.first?.voice.style, "the earlier job keeps what it was queued with")
        var own = store.snapshot.agents[0]; own.voice.style = "huola"; try store.save(own)
        try store.receive(Report(nativeID: "r3", agent: own.id, text: "★ 第三条", occurredAt: .now), historical: false)
        XCTAssertEqual(store.snapshot.queue.last?.voice.style, "huola")
    }
    func testEdgeFallbackKeepsStyle() {
        var voice = VoiceProfile(voiceID: "Kore", language: "ja-JP", provider: "gemini"); voice.style = "sultry"
        XCTAssertEqual(VoiceServices.edgeFallback(for: voice)?.style, "sultry")
    }
}

/// Edge streaming experiment: the first piece returns at once; later pieces wait for
/// `release()` or fail, so a test can observe playback before the report is complete.
private actor PieceGate {
    private var released = false
    private var waiters: [CheckedContinuation<Void, Never>] = []
    private(set) var synthesized: [String] = []
    let failing: String?
    init(failing: String? = nil) { self.failing = failing }
    func release() { released = true; for waiter in waiters { waiter.resume() }; waiters = [] }
    func piece(_ text: String) async throws -> Data {
        let mark = text.first { "甲乙丙".contains($0) }.map(String.init) ?? ""
        if mark != "甲" && !released { await withCheckedContinuation { waiters.append($0) } }
        if mark == failing { throw SpeechSynthesisFailure.rejected }
        synthesized.append(mark)
        return Data(mark.utf8)
    }
}
private struct PieceSynth: SpeechSynthesizer {
    let gate: PieceGate
    func synthesize(_ text: String, apiKey: String) async throws -> Data { try await gate.piece(text) }
}
/// One player per piece, finished by the test.
@MainActor private final class PieceAudio {
    var players: [StubAudioPlayer] = []
    var pieces: [String] = []
    func make(_ data: Data) -> any SpeechAudioPlayer {
        let player = StubAudioPlayer(); players.append(player); pieces.append(String(decoding: data, as: UTF8.self)); return player
    }
}
extension CloudPlaybackTests {
    private func streamingFixture(gate: PieceGate) throws -> (InboxStore, URL, VoiceServices) {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriStream-\(UUID())")
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        try store.update { $0.paused = true }  // tests queue first and start with togglePause(); a fresh store listens since #236
        let profile = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "stub", stableAgentID: "a"), name: "Stub",
                                   voice: VoiceProfile(voiceID: "stub", language: "zh-CN", provider: "edgeTTS"))
        try store.save(profile)
        // A milestone (★, no progress chime) of three 150-character sentences: three pieces of at most 180.
        let text = "★ " + ["甲", "乙", "丙"].map { String(repeating: $0, count: 150) + "。" }.joined()
        try store.receive(Report(nativeID: "long", agent: profile.id, text: text, occurredAt: .now), historical: false)
        let services = VoiceServices(credentials: MemoryVoiceCredentials(), confirmEdge: { true }, makeSynthesizer: { _ in PieceSynth(gate: gate) })
        return (store, root, services)
    }
    func testEdgeStreamingStartsOnTheFirstPieceAndPlaysPiecesInOrder() async throws {
        let gate = PieceGate()
        let (store, root, services) = try streamingFixture(gate: gate); defer { try? FileManager.default.removeItem(at: root) }
        let audio = PieceAudio()
        let player = PlaybackController(store: store, services: services, makeAudioPlayer: audio.make, streamingProviders: ["edgeTTS"])
        player.togglePause()
        try await wait { audio.players.first?.isPlaying == true }
        let pending = await gate.synthesized
        XCTAssertEqual(pending, ["甲"], "the first piece plays while later pieces are still being synthesized")
        XCTAssertEqual(store.snapshot.reports[0].playback, .playing)
        XCTAssertEqual(player.phase, .playing(voice: "stub"))

        // Pause holds the next piece even after it is ready; resume plays it.
        await gate.release()
        player.togglePause()
        audio.players[0].onCompletion?(true)
        try await Task.sleep(for: .milliseconds(150))
        XCTAssertFalse(audio.players.dropFirst().contains { $0.isPlaying }, "no piece starts while paused")
        player.togglePause()
        try await wait { audio.players.count == 2 && audio.players[1].isPlaying }
        audio.players[1].onCompletion?(true)
        try await wait { audio.players.count == 3 && audio.players[2].isPlaying }
        audio.players[2].onCompletion?(true)
        try await wait { store.snapshot.reports[0].playback == .played }
        XCTAssertEqual(audio.pieces, ["甲", "乙", "丙"])
    }
    func testEdgeStreamingFailureAfterStartStopsWithoutReplayingInAnotherVoice() async throws {
        let gate = PieceGate(failing: "乙")
        let (store, root, services) = try streamingFixture(gate: gate); defer { try? FileManager.default.removeItem(at: root) }
        let audio = PieceAudio(), speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, services: services, makeAudioPlayer: audio.make, streamingProviders: ["edgeTTS"])
        player.togglePause()
        try await wait { audio.players.first?.isPlaying == true }
        await gate.release()
        audio.players[0].onCompletion?(true)
        try await wait { store.snapshot.reports[0].playback == .failed }
        XCTAssertEqual(audio.players.count, 1)
        XCTAssertTrue(speech.submitted.isEmpty, "a half-read report is not replayed with the system voice")
        XCTAssertNil(store.snapshot.reports[0].voiceFallback)
    }
}

extension CloudPlaybackTests {
    /// #263 对比试听: the preview carries the chosen direction on the saved voice and persona, and the store is untouched.
    func testComparePreviewSendsTheChosenDeliveryWithoutSavingIt() async throws {
        let (store, root) = try fixture(provider: "doubao"); defer { try? FileManager.default.removeItem(at: root) }
        try store.removePending(except: nil)
        try store.adjustVoice(for: store.snapshot.agents[0].id) { $0.style = "sajiao" }
        let audio = StubAudioPlayer()
        let seen = SynthesisCalls()
        let keys = MemoryVoiceCredentials(); try keys.save("stub-doubao", for: .doubao)
        let services = VoiceServices(credentials: keys, confirmEdge: { true }, makeSynthesizer: { configuration in
            StubCloudSynth(provider: configuration.delivery.persona?.tone ?? "plain", calls: seen)
        })
        services.personaCatalog = PersonaLibraryLoader.bundled()
        let player = PlaybackController(store: store, services: services, makeAudioPlayer: { _ in audio })
        XCTAssertTrue(player.preview(store.snapshot.agents[0], delivery: "mature"))
        try await wait { audio.isPlaying }
        player.skip()
        try await wait { !audio.isPlaying }
        XCTAssertTrue(player.preview(store.snapshot.agents[0], delivery: ""))
        try await wait { audio.isPlaying }
        player.skip()
        let tones = await seen.providers
        XCTAssertEqual(tones, [DeliveryCatalog["mature"]?.tones[.chinese]?.tone, PersonaLibraryLoader.bundled()["sajiao"]?.tones[.chinese]?.tone].map { $0 ?? "?" })
        XCTAssertNil(store.snapshot.agents[0].voice.delivery, "comparing does not save")
    }
}
