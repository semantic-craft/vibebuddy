import XCTest
@testable import SonoriCore

final class ShortSummaryTests: XCTestCase {
    private func response(_ text: String) -> Data {
        try! JSONSerialization.data(withJSONObject: ["choices": [["finish_reason": "stop", "message": ["role": "assistant", "content": text]]]])
    }
    private var summary: ReadingSettings { var r = ReadingSettings(); r.summary = true; return r }

    func testChinesePromptAsksForShortSummaryWithKeyPoints() {
        let p = ReportEditorPrompt.instructions(summary)
        XCTAssertTrue(p.contains("约100字"))
        XCTAssertTrue(p.contains("最多150字"))
        for point in ["做了什么", "结果", "是否需要用户处理"] { XCTAssertTrue(p.contains(point), point) }
        XCTAssertFalse(p.contains("900"))
    }

    func testJapanesePromptIsShortToo() {
        var r = summary; r.language = .ja
        let p = ReportEditorPrompt.instructions(r)
        XCTAssertTrue(p.contains("約100文字"))
        XCTAssertFalse(p.contains("900"))
    }

    func testTranslationKeepsFullLength() {
        let p = ReportEditorPrompt.instructions(ReadingSettings())
        XCTAssertFalse(p.contains("约100字"))
    }

    func testChineseSummaryOverLimitIsRejectedSoFallbackCanRun() {
        let long = String(repeating: "测试通过。", count: 31) // 155 chars
        XCTAssertThrowsError(try ReportTextService.decode(response(long), reading: summary, model: "m"))
        XCTAssertNoThrow(try ReportTextService.decode(response("修复了阵容对齐，测试全部通过，不需要你处理。"), reading: summary, model: "m"))
    }

    func testEnglishSummaryGetsAlphabeticLimit() {
        let english = String(repeating: "Tests pass. ", count: 30) // 360 chars
        XCTAssertNoThrow(try ReportTextService.decode(response(english), reading: summary, model: "m"))
        XCTAssertEqual(ReportEditorPrompt.summaryLimit(for: "中文结果"), 150)
    }
}
