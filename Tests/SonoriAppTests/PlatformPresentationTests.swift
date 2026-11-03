import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class PlatformPresentationTests: XCTestCase {
    private func profile(_ source: String = "codex", _ scope: String = "fixture-account", _ id: String = "fixture-session-abcdef", name: String = "") -> AgentProfile {
        AgentProfile(id: .init(source: source, accountScope: scope, stableAgentID: id), name: name, voice: .init(voiceID: "fixture-voice", language: "zh-CN"))
    }

    func testNamesUseSourceNameThenExistingSessionContextThenFallback() {
        var speaker = profile("claude-code", "local:fixture:claude-code", name: "Claude Code · abcdef")
        var report = Report(nativeID: "fixture-report", agent: speaker.id, text: "Not a session title", occurredAt: .distantPast)
        report.requirementContext = "  修复搜索\n键盘焦点  "
        XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: [report]), "修复搜索 键盘焦点")
        speaker.name = " 来源名称 "
        XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: [report]), "来源名称")
        speaker.name = ""
        XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: []), "项目 · 会话")
        report.requirementContext = String(repeating: "文", count: 30)
        XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: [report]), String(repeating: "文", count: 24) + "…")
        XCTAssertEqual(LineupCatalog.baseName(of: profile(name: "Codex · abcdef"), reports: []), "项目 · 会话")
    }

    func testCodexLegacyNamesSkipInstructionsAndUseSourceMetadata() {
        var speaker = profile(name: "Codex · abcdef")
        var preamble = Report(nativeID: "fixture-preamble", agent: speaker.id, text: "回报", occurredAt: .distantPast)
        preamble.requirementContext = "# AGENTS.md instructions for /fixture\n<INSTRUCTIONS>规则</INSTRUCTIONS>"
        var request = Report(nativeID: "fixture-request", agent: speaker.id, text: "回报", occurredAt: .now)
        request.requirementContext = "<environment_context>fixture</environment_context>修复时间"
        XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: [preamble]), "项目 · 会话")
        XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: [request, preamble]), "修复时间")
        XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: [request], sourceName: "线程标题"), "线程标题")
        speaker.name = "自定义名称"
        XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: [request], sourceName: "线程标题"), "自定义名称")
    }

    func testEverySessionPlatformCleansNamesAndContextWithoutMutation() {
        for platform in Platform.all {
            var speaker = profile(platform.id, name: "<USER_REQUEST>/plan 修复搜索</USER_REQUEST>")
            let identity = speaker.id
            XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: []), "修复搜索")
            XCTAssertEqual(speaker.name, "<USER_REQUEST>/plan 修复搜索</USER_REQUEST>")
            speaker.name = "<INSTRUCTIONS>系统规则</INSTRUCTIONS>"
            var report = Report(nativeID: "fixture-title", agent: identity, text: "不作为标题", occurredAt: .distantPast)
            report.requirementContext = "<environment_context>fixture</environment_context><USER_REQUEST>/plan 保留真实需求</USER_REQUEST>"
            XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: [report]), "保留真实需求")
            XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: []), "项目 · 会话")
            XCTAssertEqual(LineupCatalog.baseName(of: speaker, reports: [], sourceName: "<USER_REQUEST>/plan 来源标题</USER_REQUEST>"), "来源标题")
            XCTAssertEqual(speaker.id, identity)
            XCTAssertTrue(report.requirementContext!.contains("<environment_context>"))
        }
    }

    func testDuplicateNamesAreQualifiedWithoutChangingIdentityOrStoredName() {
        let first = profile("codex", "账号A", "fixture-a", name: "图灵")
        let second = profile("codex", "账号B", "fixture-b", name: "图灵")
        XCTAssertEqual(LineupCatalog.displayName(of: first, agents: [first, second], reports: []), "图灵 · 账号1")
        XCTAssertEqual(LineupCatalog.displayName(of: first, agents: [first], reports: []), "图灵")
        XCTAssertEqual(first.name, "图灵")
        let sessions = [profile("codex", "local:fixture:codex-rollout", "fixture-a-abcdef", name: "修复"), profile("codex", "local:fixture:codex-rollout", "fixture-b-abcdef", name: "修复")]
        let names = sessions.map { LineupCatalog.displayName(of: $0, agents: sessions, reports: []) }
        XCTAssertEqual(Set(names).count, 2)
        XCTAssertTrue(names.allSatisfy { $0.hasPrefix("修复 · 账号1 · Codex #") }, "\(names)")
    }

    func testOpaqueAccountAndUnavailableVoiceIDsStayOutOfVisibleNames() {
        let first = profile("codex", "fixture-opaque-account-a", "fixture-a", name: "图灵")
        let second = profile("codex", "fixture-opaque-account-b", "fixture-b", name: "图灵")
        let name = LineupCatalog.displayName(of: first, agents: [second, first], reports: [])
        XCTAssertEqual(name, "图灵 · 账号1")
        XCTAssertFalse(name.contains(first.id.accountScope))
        XCTAssertTrue(LineupCatalog.identityTooltip(first.id).contains(first.id.accountScope))
        XCTAssertEqual(LineupCatalog.voiceName(first.voice), "系统声音（暂不可用）")
        XCTAssertEqual(first.id.accountScope, "fixture-opaque-account-a")
    }

    func testRegistryPreservesSourceOptInAndUnknownFallback() {
        let expected: [String: Bool] = ["cindy": true, "claude-code": true, "codex": false,
                                      "deepseek-harness": true, "antigravity": true, "grok-build": true,
                                      "grok-bot": true, "herdr": true]
        XCTAssertEqual(Set(Platform.all.map(\.id)), Set(expected.keys))
        for (source, requiresOptIn) in expected {
            XCTAssertEqual(Platform.named(source)?.requiresOptIn, requiresOptIn, source)
        }
        XCTAssertTrue(Platform.all.allSatisfy(\.isShortLived))
        XCTAssertEqual(Platform.display("fixture-unknown").name, "其他平台")
        XCTAssertNil(Platform.named("cursor")); XCTAssertNil(Platform.named("zcode")); XCTAssertNil(Platform.named("grok-bot-cache"))
    }
}
