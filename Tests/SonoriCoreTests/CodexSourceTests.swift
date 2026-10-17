import XCTest
import Darwin
@testable import SonoriCore

final class CodexSourceTests: XCTestCase {
    func line(_ type: String, _ payload: [String: Any]) throws -> Data {
        var data = try JSONSerialization.data(withJSONObject: ["type": type, "timestamp": "2026-10-12T00:00:00Z", "payload": payload])
        data.append(10); return data
    }
    func fixture() throws -> Data {
        try line("session_meta", ["id": "session-a"]) +
        line("event_msg", ["type": "task_started", "turn_id": "turn-a"]) +
        line("response_item", ["role": "user", "content": "private-input"]) +
        line("event_msg", ["type": "agent_message", "message": "progress-only"]) +
        line("event_msg", ["type": "task_complete", "turn_id": "turn-a", "last_agent_message": "final-report"])
    }
    func testStartupTitleBatchDoesNotParseDiscardedCompletionDates() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriTitleBatch-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let files = try autoreleasepool {
            try (0..<32).map { index in
                let file = root.appendingPathComponent("header-\(index).jsonl")
                let metadata = "{\"type\":\"session_meta\",\"payload\":{\"id\":\"header-\(index)\",\"name\":\"Header \(index)\"}}\n"
                let user = "{\"type\":\"event_msg\",\"timestamp\":\"2026-10-12T00:00:00Z\",\"payload\":{\"type\":\"user_message\",\"message\":\"Original requirement\"}}\n"
                let progress = "{\"type\":\"event_msg\",\"timestamp\":\"2026-10-12T00:00:00Z\",\"payload\":{\"type\":\"agent_message\",\"message\":\"progress\"}}\n"
                try Data((metadata + user + String(repeating: progress, count: 900)).utf8).write(to: file)
                return file
            }
        }
        let start = ProcessInfo.processInfo.systemUptime
        for (index, file) in files.enumerated() {
            XCTAssertEqual(CodexSource.displayName(url: file, scope: "fixture", expectedSession: "header-\(index)"), "Header \(index)")
        }
        let elapsed = ProcessInfo.processInfo.systemUptime - start
        print("STARTUP_TITLE_BATCH seconds=\(elapsed)")
        XCTAssertLessThanOrEqual(elapsed, HealthThresholds.standard.pollP95,
                                "A small startup title batch must fit the unchanged 100 ms work budget")
        let file = files[0]
        var data = try Data(contentsOf: file)
        data.append(try line("session_meta", ["id": "changed-session"]))
        try data.write(to: file)
        XCTAssertNil(CodexSource.displayName(url: file, scope: "fixture", expectedSession: "header-0"),
                     "Skipping report work must still validate later identity records")
    }

    func testStartupHeaderReadsReleaseDiscardedMetadataBetweenSessions() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriHeaderMemory-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let files = try autoreleasepool { () throws -> [URL] in
            let padding = String(repeating: "x", count: 60 * 1024)
            return try (0..<400).map { index in
                let file = root.appendingPathComponent("session-\(index).jsonl")
                let data = try line("session_meta", ["id": "session-\(index)", "name": "Session \(index)", "padding": padding])
                try data.write(to: file)
                return file
            }
        }
        func footprint() throws -> UInt64 {
            var usage = rusage_info_v4()
            let status = withUnsafeMutablePointer(to: &usage) { p in
                p.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(getpid(), RUSAGE_INFO_V4, $0) }
            }
            XCTAssertEqual(status, 0)
            return usage.ri_phys_footprint
        }
        let baseline = try footprint()
        var peak = baseline
        // One startup sweep, below the real machine's 1100+ connections. Each
        // valid header fits the existing 64 KiB discovery and 128 KiB title caps.
        for (index, file) in files.enumerated() {
            XCTAssertEqual(try SourceDiscovery.readCodexSession(file), "session-\(index)")
            XCTAssertEqual(CodexSource.displayName(url: file, scope: "fixture", expectedSession: "session-\(index)"), "Session \(index)")
            peak = max(peak, try footprint())
        }
        let growth = peak - baseline
        print("STARTUP_HEADER_MEMORY growthMiB=\(Double(growth) / 1_048_576)")
        XCTAssertLessThanOrEqual(growth, HealthThresholds.standard.footprintGrowthPerHour,
                                "Discarded header JSON must not accumulate across completed startup reads")
    }

    func testDisplayNameSkipsPreambleWithoutChangingReports() throws {
        let preamble = "# AGENTS.md instructions for /fixture/project\n<INSTRUCTIONS>" + String(repeating: "规则", count: 2100) + "</INSTRUCTIONS>"
        let data = try line("session_meta", ["id": "fixture-title-session", "cwd": "/fixture/demo"]) +
            line("response_item", ["role": "user", "content": [["type": "input_text", "text": preamble]]]) +
            line("response_item", ["role": "user", "content": "<environment_context>fixture</environment_context>"]) +
            line("response_item", ["role": "assistant", "content": "不要用助手文本命名"]) +
            line("event_msg", ["type": "task_started", "turn_id": "fixture-title-turn"]) +
            line("event_msg", ["type": "user_message", "message": "  修复搜索\n键盘焦点  "]) +
            line("event_msg", ["type": "user_message", "message": "不要覆盖第一条需求"]) +
            line("event_msg", ["type": "task_complete", "turn_id": "fixture-title-turn", "last_agent_message": "完成"])
        let batch = try CodexSource.parse(data, scope: "fixture")
        XCTAssertEqual(batch.displayName, "修复搜索 键盘焦点")
        XCTAssertEqual(batch.reports.first?.requirementContext, String(preamble.prefix(2000)))
        XCTAssertEqual(batch.reports.map(\.text), ["完成"])
        let combined = try line("session_meta", ["id": "fixture-combined"]) +
            line("response_item", ["role": "user", "content": [["type": "input_text", "text": preamble + "<environment_context>fixture</environment_context>真正需求"]]] )
        XCTAssertEqual(try CodexSource.parse(combined, scope: "fixture").displayName, "真正需求")
    }

    func testDisplayNameUsesTitleAndProjectFallback() throws {
        for key in ["name", "title"] {
            let data = try line("session_meta", ["id": "fixture-named", key: "线程标题", "cwd": "/fixture/demo"]) +
                line("event_msg", ["type": "user_message", "message": "第一条需求"])
            XCTAssertEqual(try CodexSource.parse(data, scope: "fixture").displayName, "线程标题")
        }
        let data = try line("session_meta", ["id": "fixture-empty", "cwd": "/fixture/demo"]) +
            line("response_item", ["role": "user", "content": "<environment_context>截断前导"])
        XCTAssertEqual(try CodexSource.parse(data, scope: "fixture").displayName, "demo · 会话")
        XCTAssertEqual(SessionTitle.displayName(title: nil), "项目 · 会话")
        XCTAssertEqual(SessionTitle.displayName(title: String(repeating: "文", count: 30)), String(repeating: "文", count: 24) + "…")
    }

    func testBadRecordsBetweenCompletionsDoNotDiscardValidReports() throws {
        let data = try fixture() + Data("{broken\n".utf8) +
            line("event_msg", ["type": "task_complete", "turn_id": "missing-start"]) +
            line("event_msg", ["type": "task_started", "turn_id": "turn-b"]) +
            line("event_msg", ["type": "task_complete", "turn_id": "turn-b", "last_agent_message": "second"])
        XCTAssertEqual(try CodexSource.parse(data, scope: "local").reports.map(\.text), ["final-report", "second"])
        XCTAssertThrowsError(try CodexSource.parse(data + line("session_meta", ["id": "replacement"]), scope: "local"))
    }
    func testOnlyExplicitCompletedReportsAndStableNativeIDs() throws {
        let a = try CodexSource.parse(fixture(), scope: "account-a")
        let b = try CodexSource.parse(fixture(), scope: "account-a")
        XCTAssertEqual(a.reports.map(\.text), ["final-report"])
        XCTAssertEqual(a.reports[0].nativeID, "turn-a")
        XCTAssertEqual(a.reports[0].requirementContext, "private-input")
        XCTAssertEqual(a.reports[0].id, b.reports[0].id)
        XCTAssertEqual(a.identity.stableAgentID, "session-a")
    }
    func testOnlyFirstUserContextIsRetained() throws {
        let data = try line("session_meta", ["id":"session-a"]) +
            line("event_msg", ["type":"user_message", "message":String(repeating:"需", count:2100)]) +
            fixture().dropFirst(try line("session_meta", ["id":"session-a"]).count)
        let result = try CodexSource.parse(data, scope:"fixture")
        XCTAssertEqual(result.reports.first?.requirementContext, String(repeating:"需", count:2000))
    }
    func testPartialAppendIgnoredUntilNewline() throws {
        var data = try fixture(); data.removeLast()
        XCTAssertTrue(try CodexSource.parse(data, scope: "local").reports.isEmpty)
        data.append(10)
        XCTAssertEqual(try CodexSource.parse(data, scope: "local").reports.count, 1)
    }
    func testReplacedFileAndAnonymousAbortRejected() throws {
        XCTAssertThrowsError(try CodexSource.parse(fixture(), scope: "local", expectedSession: "other"))
        let data = try fixture() + line("event_msg", ["type": "turn_aborted"])
        XCTAssertTrue(try CodexSource.parse(data, scope: "local").reports.isEmpty)
    }
    func testUnknownCompletionIsNotAccepted() throws {
        let data = try line("session_meta", ["id": "session-a"]) + line("event_msg", ["type": "task_complete", "turn_id": "unknown", "last_agent_message": "untrusted"])
        XCTAssertTrue(try CodexSource.parse(data, scope: "local").reports.isEmpty)
    }
}
