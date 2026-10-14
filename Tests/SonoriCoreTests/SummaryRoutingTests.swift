import XCTest
@testable import SonoriCore

private actor RouteProbe {
    var calls: [SummaryProvider] = []
    var active = 0
    var maximum = 0
    var fail: Set<SummaryProvider> = []
    var cancelled = false
    init(fail: Set<SummaryProvider> = [], cancelled: Bool = false) { self.fail = fail; self.cancelled = cancelled }
    func run(_ s: TextServiceSettings) async throws -> ProcessedText {
        let p = s.provider!; calls.append(p); active += 1; maximum = max(maximum, active)
        defer { active -= 1 }
        try await Task.sleep(for: .milliseconds(5))
        if cancelled { throw CancellationError() }
        if fail.contains(p) { throw TextProcessingFailure.network }
        return ProcessedText(text: "完成", settings: ReadingSettings(), model: s.model)
    }
}
final class SummaryRoutingTests: XCTestCase {
    func service(_ p: SummaryProvider = .qwen) -> TextServiceSettings {
        var s = TextServiceSettings(); s.provider = p; s.endpoint = p.endpoint; s.model = p.models.first ?? "fixture"; return s
    }
    func testSuccessNeverStartsBackup() async throws {
        let p = RouteProbe(); _ = try await SummaryRouting.generate(service: service()) { try await p.run($0) }
        let calls = await p.calls; XCTAssertEqual(calls, [.qwen])
    }
    func testFailureThenBackupStrictlySerialAndRetryStartsPrimary() async throws {
        let p = RouteProbe(fail: [.qwen])
        for _ in 0..<2 {
            let result = try await SummaryRouting.generate(service: service()) { try await p.run($0) }
            XCTAssertNotNil(result.fallbackReason); XCTAssertEqual(result.model, SummaryProvider.gemini.models[0])
        }
        let calls = await p.calls, maximum = await p.maximum
        XCTAssertEqual(calls, [.qwen, .gemini, .qwen, .gemini]); XCTAssertEqual(maximum, 1)
    }
    func testBothFailWithoutLoop() async {
        let p = RouteProbe(fail: [.qwen, .gemini])
        do { _ = try await SummaryRouting.generate(service: service()) { try await p.run($0) }; XCTFail() }
        catch { XCTAssertEqual(error as? TextProcessingFailure, .fallbackFailed) }
        let calls = await p.calls; XCTAssertEqual(calls, [.qwen, .gemini])
    }
    func testCancellationNeverStartsBackup() async {
        let p = RouteProbe(cancelled: true)
        do { _ = try await SummaryRouting.generate(service: service()) { try await p.run($0) }; XCTFail() }
        catch { XCTAssertTrue(error is CancellationError) }
        let calls = await p.calls; XCTAssertEqual(calls, [.qwen])
    }
    func testManualChoiceDisabledFallbackAndCustomEndpointRemainSelected() async {
        var disabled = service(); disabled.geminiFallback = false
        var custom = service(); custom.endpoint = "https://example.invalid/custom"
        for s in [service(.openai), service(.gemini), disabled, custom] {
            let p = RouteProbe(fail: [.qwen, .openai, .gemini])
            do { _ = try await SummaryRouting.generate(service: s) { try await p.run($0) }; XCTFail() } catch {}
            let calls = await p.calls; XCTAssertEqual(calls, [s.provider!])
        }
    }
    func testCancelledParentDoesNotLaunchFallback() async throws {
        let p = RouteProbe(fail: [.qwen])
        let selected = service()
        let task = Task { try await SummaryRouting.generate(service: selected) { try await p.run($0) } }
        task.cancel()
        do { _ = try await task.value; XCTFail() } catch { XCTAssertTrue(error is CancellationError) }
        let calls = await p.calls; XCTAssertTrue(calls.isEmpty)
    }
    func testFailedHTTPResultIsNotCachedForManualRetry() async {
        let cache = ReportTextCache(), p = RouteProbe(fail: [.qwen]), s = service()
        for _ in 0..<2 {
            do { _ = try await cache.value(for: "retry", cacheFailures: false) { try await p.run(s) }; XCTFail() } catch {}
        }
        let calls = await p.calls; XCTAssertEqual(calls, [.qwen, .qwen])
    }
    func testOldConfigurationAndStyleRawValuesSurvive() throws {
        let s = service(); let decoded = try JSONDecoder().decode(TextServiceSettings.self, from: JSONEncoder().encode(s))
        XCTAssertNil(decoded.geminiFallback); XCTAssertEqual(decoded.id, s.id)
        let old = Data(#"{"style":"decision","customPrompt":"kept"}"#.utf8)
        let style = try JSONDecoder().decode(ContentStyleConfiguration.self, from: old)
        XCTAssertEqual(style.style.label, "详细"); XCTAssertEqual(style.customPrompt, "kept")
        XCTAssertEqual(ContentStyle.concise.label, "简短")
    }
}
