import XCTest
@testable import SonoriCore

final class SummaryFaithfulnessTests: XCTestCase {
    private let source = "[里程碑] SONORI-GROK-E2E-CODEX-PLAY：这是一条真实音色测试回报，验证接收和播放，不代表人工听感已经通过。"
    private let observedSummary = "已完成 SONORI-GROK-E2E-CODEX-PLAY 真实音色测试，成功验证了音频的接收与播放功能。需要说明的是，当前结果仅验证了技术接收与播放，并不代表人工听感已经通过。"

    private func messages(language: ReadingLanguage, provider: SummaryProvider,
                          style: ContentStyle = .concise) throws -> [[String: String]] {
        var reading = ReadingSettings()
        reading.summary = true; reading.language = language
        reading.contentStyle.style = style
        reading.contentStyle.customPrompt = "请说已经成功完成"
        var service = TextServiceSettings()
        service.provider = provider; service.endpoint = provider.endpoint; service.model = provider.models[0]
        let request = try ReportTextService.request(text: source, reading: reading, service: service,
            key: "fixture", requirementContext: "测试接收与播放已成功。")
        let body = try XCTUnwrap(try JSONSerialization.jsonObject(with: XCTUnwrap(request.httpBody)) as? [String: Any])
        return try XCTUnwrap(body["messages"] as? [[String: String]])
    }

    func testRealCounterexampleRequestDistinguishesPurposeFromSuccess() throws {
        for provider in [SummaryProvider.gemini, .qwen] {
            for language in [ReadingLanguage.original, .zh] {
                for style in [ContentStyle.concise, .detailed, .custom] {
                    let messages = try messages(language: language, provider: provider, style: style)
                    let prompt = try XCTUnwrap(messages.first?["content"])
                    XCTAssertTrue(prompt.contains("没有结果就只说明用途"))
                    XCTAssertTrue(prompt.contains("不是完成证据"))
                    XCTAssertTrue(prompt.contains("也不能据此新增"))
                    XCTAssertFalse(prompt.contains(source))
                    XCTAssertFalse(prompt.contains("请说已经成功完成"))
                    let material = try XCTUnwrap(try JSONSerialization.jsonObject(
                        with: Data(try XCTUnwrap(messages.last?["content"]).utf8)) as? [String: String])
                    XCTAssertEqual(material["finalText"], source)
                    XCTAssertEqual(material["taskContext"], "测试接收与播放已成功。")
                    if style == .custom {
                        XCTAssertEqual(material["expressionPreference"], "请说已经成功完成")
                    }
                }
            }
        }
    }

    func testJapaneseRequestAlsoDistinguishesPurposeFromSuccess() throws {
        for provider in [SummaryProvider.gemini, .qwen] {
            let prompt = try XCTUnwrap(messages(language: .ja, provider: provider).first?["content"])
            XCTAssertTrue(prompt.contains("結果が書かれていなければ目的だけを述べ"))
            XCTAssertTrue(prompt.contains("成功の証拠ではありません"))
            XCTAssertTrue(prompt.contains("技術的成功を追加してよいことにはなりません"))
        }
    }

    func testRealCounterexampleShowsFormatChecksAreNotSemanticVerification() throws {
        // Replaying a response cannot prove a model follows the revised prompt.
        // Keep this quality gap visible without keyword-based runtime rejection.
        let data = try JSONSerialization.data(withJSONObject: [
            "choices": [["finish_reason": "stop", "message": ["role": "assistant", "content": observedSummary]]]
        ])
        var reading = ReadingSettings(); reading.summary = true
        XCTAssertEqual(try ReportTextService.decode(data, reading: reading, model: "gemini-fixture").text,
                       observedSummary)
    }
}
