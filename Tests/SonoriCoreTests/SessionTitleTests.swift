import XCTest
@testable import SonoriCore

final class SessionTitleTests: XCTestCase {
    func testWrappersPreambleAndLeadingCommandsKeepRealRequest() {
        let preamble = "# AGENTS.md instructions for /fixture\n<INSTRUCTIONS>规则</INSTRUCTIONS>"
        let request = "<USER_REQUEST>\n /plan 修复搜索\n键盘焦点 </USER_REQUEST>"
        XCTAssertEqual(SessionTitle.userMessage(preamble + "<environment_context>fixture</environment_context>" + request), "修复搜索 键盘焦点")
        XCTAssertEqual(SessionTitle.userMessage("<user_request>/plan /review 保留 /plan 和 <Widget> 示例</user_request>"), "保留 /plan 和 <Widget> 示例")
        XCTAssertEqual(SessionTitle.userMessage("/plan <INSTRUCTIONS>规则</INSTRUCTIONS>真实需求"), "真实需求")
        XCTAssertEqual(SessionTitle.userMessage("<user_query> /plan 修复 Cursor </user_query>"), "修复 Cursor")
        XCTAssertEqual(SessionTitle.userMessage("/fixture/project 文件"), "/fixture/project 文件")
    }

    func testEmptyAndIncompletePreamblesFallBackToProject() {
        for text in ["", "/plan", "<USER_REQUEST> /plan </USER_REQUEST>",
                     "<INSTRUCTIONS>规则</INSTRUCTIONS><environment_context>fixture</environment_context>",
                     "<environment_context>未闭合", "# AGENTS.md instructions for /fixture"] {
            XCTAssertNil(SessionTitle.userMessage(text))
            XCTAssertEqual(SessionTitle.displayName(title: text), "项目 · 会话")
            XCTAssertEqual(SessionTitle.displayName(title: text, project: "demo"), "demo · 会话")
        }
    }

    func testLongMessagesAreCappedQuickly() {
        let long = "修复 " + String(repeating: "很长的报告内容 ", count: 200_000)
        let start = Date()
        let title = SessionTitle.userMessage(long)
        XCTAssertLessThan(Date().timeIntervalSince(start), 1)
        XCTAssertEqual(title?.hasPrefix("修复 很长的报告内容"), true)
        XCTAssertLessThanOrEqual(title?.count ?? 0, 200)
    }

    func testCodexAppBlocksAndReviewPromptsGetReadableTitles() {
        XCTAssertEqual(SessionTitle.userMessage("<external_codex_apps_open_page>\n{\"url\":\"x\"}\n</external_codex_apps_open_page>\n安装 Magpie"), "安装 Magpie")
        XCTAssertEqual(SessionTitle.userMessage("Review the code changes against the base branch 'origin/main'. The merge base commit is abc."), "代码审查 · origin/main")
    }
    func testCodexUserActionWrappersGetReadableTitles() {
        XCTAssertEqual(SessionTitle.userMessage("<user_action>\n <context>User initiated a review task.</context>\n <action>review</action>\n <results>long</results></user_action>"), "处理审查意见")
        XCTAssertEqual(SessionTitle.userMessage("<user_action><action>fix</action></user_action>"), "操作 · fix")
    }
}
