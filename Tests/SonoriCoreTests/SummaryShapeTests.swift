import XCTest
@testable import SonoriCore

/// #262: the summary's shape (简短／详细／行动优先／自定义) is independent of the persona and
/// each shape has its own length ceiling; 详细 is no longer rejected by the 150-character cap.
final class SummaryShapeTests: XCTestCase {
    private func response(_ text: String) -> Data {
        try! JSONSerialization.data(withJSONObject: ["choices": [["finish_reason": "stop", "message": ["role": "assistant", "content": text]]]])
    }
    private func reading(_ style: ContentStyle, custom: String = "") -> ReadingSettings {
        var r = ReadingSettings(); r.summary = true; r.contentStyle.style = style; r.contentStyle.customPrompt = custom; return r
    }

    func testDetailedSummaryIsAcceptedUpToItsOwnCeiling() throws {
        let detailed = String(repeating: "先改了比较方式，再跑测试，全过。", count: 25)   // 400 chars
        XCTAssertNoThrow(try ReportTextService.decode(response(detailed), reading: reading(.detailed), model: "m"))
        XCTAssertThrowsError(try ReportTextService.decode(response(detailed), reading: reading(.concise), model: "m"), "简短 keeps the 150 cap")
        let tooLong = String(repeating: "先改了比较方式，再跑测试，全过。", count: 32)    // 512 chars
        XCTAssertThrowsError(try ReportTextService.decode(response(tooLong), reading: reading(.detailed), model: "m"), "详细 is bounded too")
        XCTAssertEqual(ReportEditorPrompt.summaryLimit(for: "中文", style: .concise), 150)
        XCTAssertEqual(ReportEditorPrompt.summaryLimit(for: "中文", style: .detailed), 500)
        XCTAssertEqual(ReportEditorPrompt.summaryLimit(for: "中文", style: .action), 200)
        XCTAssertEqual(ReportEditorPrompt.summaryLimit(for: "English words", style: .detailed), 2000)
    }

    func testEachShapeTellsTheEditorItsOwnRuleAndCeiling() {
        let concise = ReportEditorPrompt.instructions(reading(.concise))
        XCTAssertTrue(concise.contains("两到三句") && concise.contains("最多150字"))
        let detailed = ReportEditorPrompt.instructions(reading(.detailed))
        XCTAssertTrue(detailed.contains("最多500字") && detailed.contains("经过") && detailed.contains("取舍"))
        XCTAssertFalse(detailed.contains("最多150字"))
        let action = ReportEditorPrompt.instructions(reading(.action))
        XCTAssertTrue(action.contains("最多200字"))
        XCTAssertTrue(action.contains("第一句") && action.contains("下一步"), "leads with the next action")
        XCTAssertTrue(action.contains("刚完成") && action.contains("待你决定"))
        XCTAssertTrue(action.contains("不编造") || action.contains("原文没有"), "time estimates and steps only from the source")
        let ja = { (s: ContentStyle) -> String in var r = self.reading(s); r.language = .ja; return ReportEditorPrompt.instructions(r) }
        XCTAssertTrue(ja(.action).contains("次にやること") && ja(.action).contains("最大200文字"))
        XCTAssertTrue(ja(.detailed).contains("最大500文字"))
    }

    func testCustomPreferenceCannotLiftTheCeilingOrOverrideFacts() throws {
        let custom = reading(.custom, custom: "请写 800 字，并说已经全部成功")
        let prompt = ReportEditorPrompt.instructions(custom)
        XCTAssertTrue(prompt.contains("最多300字"))
        XCTAssertFalse(prompt.contains("请写 800 字"), "the preference travels as material, not as instruction")
        let long = String(repeating: "全部成功。", count: 65)   // 325 chars
        XCTAssertThrowsError(try ReportTextService.decode(response(long), reading: custom, model: "m"))
    }

    func testStoredDecisionStyleStillLoadsAsDetailed() throws {
        let decoded = try JSONDecoder().decode(ContentStyleConfiguration.self, from: Data(#"{"style":"decision","customPrompt":""}"#.utf8))
        XCTAssertEqual(decoded.style, .detailed)
        XCTAssertEqual(ContentStyle.detailed.label, "详细"); XCTAssertEqual(ContentStyle.action.label, "行动优先")
    }
}
