import XCTest
@testable import SonoriCore

final class ShortSummaryTests: XCTestCase {
    private func response(_ text: String) -> Data {
        try! JSONSerialization.data(withJSONObject: ["choices": [["finish_reason": "stop", "message": ["role": "assistant", "content": text]]]])
    }
    private var summary: ReadingSettings { var r = ReadingSettings(); r.summary = true; return r }

    func testChinesePromptAsksForASpokenDigestWithKeyPoints() {
        let p = ReportEditorPrompt.instructions(summary)
        XCTAssertTrue(p.contains("约100到200字"))
        XCTAssertTrue(p.contains("最多300字"))
        for point in ["结论", "要点", "风险", "待办"] { XCTAssertTrue(p.contains(point), point) }
        XCTAssertFalse(p.contains("900"))
    }

    func testJapanesePromptIsShortToo() {
        var r = summary; r.language = .ja
        let p = ReportEditorPrompt.instructions(r)
        XCTAssertTrue(p.contains("約100〜200文字"))
        XCTAssertFalse(p.contains("900"))
    }

    func testTranslationKeepsFullLength() {
        let p = ReportEditorPrompt.instructions(ReadingSettings())
        XCTAssertFalse(p.contains("约100到200字"))
        XCTAssertTrue(p.contains("忠实翻译全文"))
    }

    func testChineseSummaryOverLimitIsRejectedSoFallbackCanRun() {
        let digest = String(repeating: "测试通过。", count: 40) // 200 chars: a full digest, rejected under the old 150 cap
        XCTAssertNoThrow(try ReportTextService.decode(response(digest), reading: summary, model: "m"))
        let long = String(repeating: "测试通过。", count: 61) // 305 chars
        XCTAssertThrowsError(try ReportTextService.decode(response(long), reading: summary, model: "m"))
        XCTAssertNoThrow(try ReportTextService.decode(response("修复了阵容对齐，测试全部通过，不需要你处理。"), reading: summary, model: "m"))
    }

    func testJapaneseConciseAllows450CharactersButStillRejectsLongerText() {
        var reading = summary; reading.language = .ja
        let sentence = "修正をインストールしましたが、聞こえ方はまだ確認していません。"
        let text = String(repeating: sentence, count: 20)
        XCTAssertNoThrow(try ReportTextService.decode(response(String(text.prefix(450))), reading: reading, model: "fixture"))
        XCTAssertThrowsError(try ReportTextService.decode(response(String(text.prefix(451))), reading: reading, model: "fixture")) {
            XCTAssertEqual($0 as? TextProcessingFailure, .invalidOutput)
        }
    }

    func testEnglishSummaryGetsAlphabeticLimit() {
        let english = String(repeating: "Tests pass. ", count: 30) // 360 chars
        XCTAssertNoThrow(try ReportTextService.decode(response(english), reading: summary, model: "m"))
        XCTAssertEqual(ReportEditorPrompt.summaryLimit(for: "中文结果"), 300)
    }
}
