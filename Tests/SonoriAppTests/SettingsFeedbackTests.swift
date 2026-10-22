import XCTest
import SonoriAudio
import SonoriCore
@testable import SonoriApp

@MainActor private final class RecordingLedger: ConnectionLedger {
    var dates: [VoiceProvider: Date] = [:]
    func verifiedAt(_ provider: VoiceProvider) -> Date? { dates[provider] }
    func setVerified(_ provider: VoiceProvider, at date: Date?) { dates[provider] = date }
}

/// Counts requests and, while closed, parks each one so a test can look at the in-flight status.
private final class GatedSynth: SpeechSynthesizer, @unchecked Sendable {
    private let lock = NSLock()
    private var open: Bool
    private var calls = 0
    private var parked: [CheckedContinuation<Void, Never>] = []
    private let failure: SpeechSynthesisFailure?
    init(open: Bool = true, failure: SpeechSynthesisFailure? = nil) { self.open = open; self.failure = failure }
    var requests: Int { lock.withLock { calls } }
    func synthesize(_ text: String, apiKey: String) async throws -> Data {
        await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
            let proceed: Bool = lock.withLock {
                calls += 1
                if open { return true }
                parked.append(continuation); return false
            }
            if proceed { continuation.resume() }
        }
        if let failure { throw failure }
        return Data([1])
    }
    func release() {
        let waiting = lock.withLock { open = true; let w = parked; parked = []; return w }
        waiting.forEach { $0.resume() }
    }
}

/// 设置页反馈（#314–#317）：状态与按钮同源、保存与导出有回音、静音时间中文。
@MainActor final class SettingsFeedbackTests: XCTestCase {
    private func temporaryRoot() -> URL { FileManager.default.temporaryDirectory.appendingPathComponent("SettingsFeedback-\(UUID())") }
    private func waitUntil(_ what: String, timeout: Duration = .seconds(5), _ condition: @MainActor () -> Bool) async throws {
        let deadline = ContinuousClock.now + timeout
        while !condition() {
            guard ContinuousClock.now < deadline else { return XCTFail("timed out: \(what)") }
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    /// #314：行里的状态文字、AX 值和按钮由同一个状态推出；无需密钥的服务商未测试时按钮是「测试」，不是「连接…」。
    func testVoiceRowTextAndButtonComeFromOneStatus() throws {
        XCTAssertEqual(ConnectionStatus.untested(keyless: true).text, "无需密钥 · 待测试")
        XCTAssertEqual(ConnectionStatus.untested(keyless: true).action, .test)
        XCTAssertEqual(ConnectionStatus.untested(keyless: false).text, "已保存 · 待测试")
        XCTAssertEqual(ConnectionStatus.untested(keyless: false).action, .test)
        XCTAssertEqual(ConnectionStatus.unconfigured.action, .connect)
        XCTAssertEqual(ConnectionStatus.verified(at: nil).text, "已连接")
        XCTAssertEqual(ConnectionStatus.verified(at: nil).action, .retest)
        XCTAssertEqual(ConnectionStatus.failed("x").text, "出错 · x")
        XCTAssertEqual(ConnectionStatus.failed("x").action, .retest)
        XCTAssertEqual(ConnectionStatus.keychainTimedOut.action, .retryRead)
        for busy in [ConnectionStatus.reading, .testing, .updatingKey, .waitingForKeychain] { XCTAssertNil(busy.action, busy.text) }
        XCTAssertEqual(ConnectionAction.test.title, "测试")
        XCTAssertEqual(ConnectionAction.retest.title, "重新测试")
        XCTAssertEqual(ConnectionAction.connect.title, "连接…")
        XCTAssertEqual(ConnectionAction.test.label("Edge 朗读"), "测试 Edge 朗读")
        XCTAssertEqual(ConnectionAction.connect.label("Grok"), "连接 Grok")
        let services = VoiceServices(credentials: MemoryVoiceCredentials(), confirmEdge: { true }, makeSynthesizer: { _ in GatedSynth() })
        XCTAssertEqual(services.status(.edgeTTS), .untested(keyless: true))
        XCTAssertEqual(services.status(.grok), .unconfigured)
        let ledger = RecordingLedger(); ledger.dates[.edgeTTS] = Date(timeIntervalSince1970: 1_760_000_000)
        services.ledger = ledger
        XCTAssertEqual(services.status(.edgeTTS), .verified(at: ledger.dates[.edgeTTS]))
        XCTAssertTrue(services.status(.edgeTTS).text.hasPrefix("已连接 · 上次测试 "), services.status(.edgeTTS).text)
    }

    /// #314：行内「测试」先显示「正在测试…」再落到结果；隔离模式只确认配置，不碰服务；取消不留下「正在测试…」。
    func testRowTestShowsProgressThenTheResultAndSkipsTheServiceWhenIsolated() async throws {
        let credentials = MemoryVoiceCredentials(); try credentials.save("stub", for: .grok)
        let synth = GatedSynth(open: false)
        let services = VoiceServices(credentials: credentials, confirmEdge: { true }, makeSynthesizer: { _ in synth })
        await services.test(.grok, settings: VoiceProviderSettings(), isolated: true)
        XCTAssertEqual(services.statuses[.grok], .isolated)
        XCTAssertEqual(services.status(.grok).action, .test)
        XCTAssertEqual(synth.requests, 0, "an isolated run never reaches the service")
        let running = Task { await services.test(.grok, settings: VoiceProviderSettings(), isolated: false) }
        try await waitUntil("the stub receives the test") { synth.requests == 1 }
        XCTAssertEqual(services.statuses[.grok], .testing)
        XCTAssertNil(services.status(.grok).action, "no button while the test runs")
        synth.release()
        guard case .success = await running.value else { return XCTFail("the stub answers") }
        XCTAssertEqual(services.statuses[.grok], .verified(at: nil))

        let gate = GatedSynth(open: false)
        let cancelling = VoiceServices(credentials: credentials, confirmEdge: { true }, makeSynthesizer: { _ in gate })
        await cancelling.test(.grok, settings: VoiceProviderSettings(), isolated: true)
        let cancelled = Task { await cancelling.test(.grok, settings: VoiceProviderSettings(), isolated: false) }
        try await waitUntil("the second stub receives the test") { gate.requests == 1 }
        cancelled.cancel(); gate.release()
        _ = await cancelled.value
        XCTAssertEqual(cancelling.statuses[.grok], .isolated, "a cancelled test leaves no 正在测试… behind")

        let rejected = VoiceServices(credentials: credentials, confirmEdge: { true }, makeSynthesizer: { _ in GatedSynth(failure: .rejected) })
        guard case .failure = await rejected.test(.grok, settings: VoiceProviderSettings(), isolated: false) else { return XCTFail("the stub rejects") }
        XCTAssertEqual(rejected.statuses[.grok], .failed(VoiceServices.message(SpeechSynthesisFailure.rejected)))
        XCTAssertEqual(rejected.status(.grok).action, .retest)
    }

    /// #314：摘要行同样由一个状态决定文字与按钮；隔离模式下的测试不读凭据、不发请求、不改上次测试。
    func testSummaryRowStatusDrivesTextAndButton() async throws {
        XCTAssertEqual(SummaryConnectionStatus.unconfigured.text, "未连接")
        XCTAssertEqual(SummaryConnectionStatus.unconfigured.action, .connect)
        XCTAssertEqual(SummaryConnectionStatus.untested(label: "DeepSeek").text, "DeepSeek · 待测试")
        XCTAssertEqual(SummaryConnectionStatus.untested(label: "DeepSeek").action, .test)
        XCTAssertEqual(SummaryConnectionStatus.verified(label: "DeepSeek", at: nil).text, "已连接 · DeepSeek")
        XCTAssertEqual(SummaryConnectionStatus.verified(label: "DeepSeek", at: nil).action, .retest)
        XCTAssertNil(SummaryConnectionStatus.testing(label: "DeepSeek").action)
        XCTAssertEqual(SummaryConnectionStatus.testing(label: "DeepSeek").text, "DeepSeek · 正在测试…")
        XCTAssertEqual(SummaryConnectionStatus.failed(label: "DeepSeek", reason: "x").text, "DeepSeek · 出错 · x")
        XCTAssertEqual(SummaryConnectionStatus.failed(label: "DeepSeek", reason: "x").action, .retest)
        let root = temporaryRoot(); defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        XCTAssertEqual(SummaryConnectionStatus.resolve(store), .unconfigured)
        var service = TextServiceSettings()
        service.provider = .deepseek; service.endpoint = SummaryProvider.deepseek.endpoint; service.model = "deepseek-chat"
        try store.update { $0.textService = service }
        XCTAssertEqual(SummaryConnectionStatus.resolve(store), .untested(label: "DeepSeek"))
        let when = Date(timeIntervalSince1970: 1_760_000_000)
        try store.setConnectionVerified(InboxStore.summaryConnectionKey, at: when)
        XCTAssertEqual(SummaryConnectionStatus.resolve(store), .verified(label: "DeepSeek", at: when))
        XCTAssertTrue(SummaryConnectionStatus.resolve(store).text.hasPrefix("已连接 · DeepSeek · 上次测试 "))
        let isolated = await TextServiceEditor.runTest(service, store: store, isolated: true)
        XCTAssertEqual(isolated, .isolated(label: "DeepSeek"))
        XCTAssertEqual(isolated.text, "DeepSeek · 已配置 · 隔离模式")
        XCTAssertEqual(store.connectionVerified(InboxStore.summaryConnectionKey), when, "an isolated run neither verifies nor voids")
    }

    /// #315：成功提示不再占错误槽，而是独立的保存结果加操作提示；禁用的「保存风格」说明原因。
    func testSaveStyleReportsSuccessApartFromErrorsAndExplainsADisabledButton() throws {
        let root = temporaryRoot(); defer { try? FileManager.default.removeItem(at: root) }
        let store = ContentStyleStore(url: root.appendingPathComponent("style.json"))
        let inbox = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let model = AppModel(store: inbox, housekeeping: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()))
        let current = store.configuration
        XCTAssertEqual(ContentStyleEditor.saveBlockedReason(draft: current, current: current), "没有改动")
        var draft = current; draft.style = .custom; draft.customPrompt = "   "
        XCTAssertEqual(ContentStyleEditor.saveBlockedReason(draft: draft, current: current), "自定义偏好不能为空")
        draft.customPrompt = String(repeating: "多", count: 2001)
        XCTAssertEqual(ContentStyleEditor.saveBlockedReason(draft: draft, current: current), "超过 2000 字")
        draft.customPrompt = "先说结论"
        XCTAssertNil(ContentStyleEditor.saveBlockedReason(draft: draft, current: current))
        XCTAssertEqual(ContentStyleEditor.save(draft, to: store, model: model), .saved)
        XCTAssertEqual(store.configuration, draft)
        XCTAssertEqual(model.notice, "播报内容已保存")
        var invalid = draft; invalid.customPrompt = ""
        XCTAssertEqual(ContentStyleEditor.save(invalid, to: store, model: model), .failed("风格保存失败，原设置保留。"))
        XCTAssertEqual(store.configuration, draft, "a failed save keeps the previous style")
    }

    /// #316：导出成功说导到了哪个文件；失败写错误槽；二者互斥。
    func testExportSaysWhereTheLedgerWentOrWhyItDidNot() throws {
        let root = temporaryRoot()
        let suite = "SettingsFeedback-\(UUID())", defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite); try? FileManager.default.removeItem(at: root) }
        let dashboard = StatusDashboard(directory: root, isolated: true, defaults: defaults, writerOwned: true, activity: { (0, false, false) })
        defer { dashboard.stop() }
        let folder = root.appendingPathComponent("export", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let target = folder.appendingPathComponent("sonori-status.md")
        dashboard.export(to: target)
        XCTAssertEqual(dashboard.notice, "已导出到 sonori-status.md")
        XCTAssertNil(dashboard.error)
        XCTAssertEqual(try String(contentsOf: target, encoding: .utf8), dashboard.exportText)
        dashboard.export(to: root.appendingPathComponent("missing/nowhere.md"))
        XCTAssertNil(dashboard.notice)
        XCTAssertTrue(dashboard.error?.hasPrefix("导出台账失败") == true, dashboard.error ?? "nil")
    }

    /// #317：静音时间用中文日期，不出现英文月份或 AM/PM。
    func testMutedSinceIsWordedInChinese() {
        let text = AnnounceSettingsView.mutedSince(Date(timeIntervalSince1970: 1_760_000_000))
        XCTAssertNil(text.range(of: "[A-Za-z]", options: .regularExpression), text)
        XCTAssertNotNil(text.range(of: #"^自 \d{1,2}月\d{1,2}日 \d{2}:\d{2} 起只记不播$"#, options: .regularExpression), text)
    }
}
