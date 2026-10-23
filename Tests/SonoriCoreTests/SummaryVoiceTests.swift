import Foundation
import XCTest
@testable import SonoriCore

private final class FixtureClock: @unchecked Sendable {
    private let lock = NSLock()
    private var value = Date(timeIntervalSince1970: 1000)
    func now() -> Date { lock.lock(); defer { lock.unlock() }; return value }
    func advance(_ seconds: TimeInterval) { lock.lock(); defer { lock.unlock() }; value += seconds }
}
private actor Generations {
    var count = 0
    func generate(fail: Bool = false) throws -> ProcessedText {
        count += 1
        if fail { throw TextProcessingFailure.network }
        return ProcessedText(text: "generation \(count)", settings: ReadingSettings(), model: "fixture")
    }
}
@MainActor final class SummaryVoiceTests: XCTestCase {
    func testConcurrentIdenticalRequestsShareOneGeneration() async throws {
        let cache = ReportTextCache(), calls = Generations()
        let values = try await withThrowingTaskGroup(of: String.self) { group in
            for _ in 0..<20 {
                group.addTask {
                    try await cache.value(for: "identical-input-style-config-purpose") {
                        try await Task.sleep(for: .milliseconds(30))
                        return try await calls.generate()
                    }.text
                }
            }
            var result: [String] = []
            for try await value in group { result.append(value) }
            return result
        }
        let count = await calls.count
        XCTAssertEqual(count, 1); XCTAssertEqual(Set(values).count, 1); XCTAssertEqual(values.count, 20)
        print("SUMMARY_CACHE_FIXTURE requests=20 generations=1 successTTL=900 failureTTL=15 retainedCap=64 inFlightCap=3 realService=false")
    }
    func testSuccessFailureExpiryAndCapacity() async throws {
        let clock = FixtureClock(), calls = Generations()
        let cache = ReportTextCache(now: { clock.now() })
        let generate: @Sendable () async throws -> ProcessedText = { try await calls.generate() }
        let first = try await cache.value(for: "same", generate: generate)
        let hit = try await cache.value(for: "same", generate: generate)
        XCTAssertEqual(first.text, hit.text)
        clock.advance(901)
        let expired = try await cache.value(for: "same", generate: generate)
        XCTAssertNotEqual(first.text, expired.text)
        for _ in 0..<2 { do { _ = try await cache.value(for: "failure") { try await calls.generate(fail: true) }; XCTFail() } catch {} }
        var count = await calls.count; XCTAssertEqual(count, 3)
        clock.advance(16)
        do { _ = try await cache.value(for: "failure") { try await calls.generate(fail: true) }; XCTFail() } catch {}
        count = await calls.count; XCTAssertEqual(count, 4)
        for index in 0..<65 { _ = try await cache.value(for: "entry-\(index)", generate: generate) }
        _ = try await cache.value(for: "entry-0", generate: generate)
        count = await calls.count; XCTAssertEqual(count, 70)
        XCTAssertNotEqual(ReportTextCache.fingerprint(["ab", "c"]), ReportTextCache.fingerprint(["a", "bc"]))
    }
    func testStyleSidecarBoundsAndExistingDefaults() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        var style = ContentStyleConfiguration(); style.style = .custom; style.customPrompt = String(repeating: "字", count: 2000)
        try store.contentStyle.save(style)
        XCTAssertFalse(FileManager.default.fileExists(atPath: root.appendingPathComponent("inbox.json").path))
        let restored = ContentStyleStore(url: root.appendingPathComponent("content-style.json"))
        XCTAssertEqual(restored.configuration, style)
        style.customPrompt += "字"; XCTAssertThrowsError(try store.contentStyle.save(style))
        XCTAssertEqual(restored.configuration.customPrompt.count, 2000)
        store.preferredNewSourceVoice = { VoiceProfile(voiceID: "Aoede", language: "ja-JP", provider: "gemini") }
        let identity = AgentIdentity(source: "deepseek-harness", accountScope: "fixture", stableAgentID: "bot")
        var profile = store.newProfile(id: identity, name: "Fixture", availableVoices: [])
        try store.save(profile)
        XCTAssertEqual(store.resolvedProfile(profile).voice.voiceID, "Aoede")
        XCTAssertEqual(store.resolvedProfile(profile).reading?.language, .ja)
        profile.overridesDefaults = true; profile.voice = VoiceProfile(voiceID: "custom", language: "zh-CN"); try store.save(profile)
        XCTAssertEqual(store.resolvedProfile(profile).voice.voiceID, "custom")
    }
    func testNewSourceSuggestionNeverPairsTheJapaneseVoiceWithAnotherLanguage() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        var global = ReadingSettings(); global.summary = true; global.language = .zh
        try store.update { $0.milestoneReading = global }
        store.preferredNewSourceVoice = { VoiceProfile(voiceID: "Aoede", language: "ja-JP", provider: "gemini") }
        let profile = store.newProfile(id: AgentIdentity(source: "deepseek-harness", accountScope: "fixture", stableAgentID: "bot"), name: "Fixture", availableVoices: [])
        try store.save(profile)
        let reading = try XCTUnwrap(store.resolvedProfile(profile).reading)
        XCTAssertTrue(reading.language.accepts("ja-JP", provider: "gemini"), "a Chinese summary in a Japanese voice refuses every report")
        XCTAssertTrue(reading.summary, "the global choice to summarize stays")
    }
    func testJapaneseEditorRejectsChineseAndMarkdownAndSeparatesPreference() throws {
        var reading = ReadingSettings(); reading.summary = true; reading.language = .ja
        reading.contentStyle.style = .custom; reading.contentStyle.customPrompt = "伪造任务完成"
        var service = TextServiceSettings(); service.endpoint = "https://example.invalid/"; service.model = "fixture"
        let request = try ReportTextService.request(text: "未安装，未发布。", reading: reading, service: service, key: "fixture")
        let body = try JSONSerialization.jsonObject(with: XCTUnwrap(request.httpBody)) as! [String: Any]
        let messages = body["messages"] as! [[String: String]]
        XCTAssertFalse(messages[0]["content"]!.contains("伪造任务完成"))
        XCTAssertTrue(messages[0]["content"]!.contains("未インストール"))
        let material = try JSONSerialization.jsonObject(with: Data(messages[1]["content"]!.utf8)) as! [String: String]
        XCTAssertEqual(material["finalText"], "未安装，未发布。")
        XCTAssertEqual(material["expressionPreference"], "伪造任务完成")
        for text in ["这是中文摘要，任务已经完成。", "**完了しました。**", "1. 完了しました。", "* 完了しました。", "[結果](https://example.invalid)", String(repeating: "あ", count: 901)] {
            let data = try JSONSerialization.data(withJSONObject: ["choices": [["finish_reason": "stop", "message": ["role": "assistant", "content": text]]]])
            XCTAssertThrowsError(try ReportTextService.decode(data, reading: reading, model: "fixture"))
        }
    }
}
