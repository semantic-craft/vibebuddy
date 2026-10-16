import XCTest
@testable import SonoriCore

/// Write-budget gates for the SQLite inbox (#137), run by `scripts/check-performance.sh`.
/// `writtenBytes` counts the WAL frames each commit appends (page + frame header).
/// On the v4 JSON store every one of these changes rewrote the whole manifest, so
/// the cost grew with the number of reports.
@MainActor final class InboxWriteBudgetTests: XCTestCase {
    static let budget = 16 * 1024
    let now = Date(timeIntervalSince1970: 1_800_000_000)

    private func store(reports count: Int) throws -> (InboxStore, AgentProfile, URL) {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriBudget-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox-v1.json"), database: root.appendingPathComponent("inbox.sqlite"))
        XCTAssertTrue(store.usesDatabase)
        let agent = AgentProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "budget"), name: "Budget",
                                 voice: VoiceProfile(voiceID: "stub", language: "zh-CN"))
        try store.save(agent)
        // A realistic hot zone: every report has a few hundred bytes of body.
        try store.update { state in
            state.reports = (0..<count).map {
                Report(nativeID: "turn-\($0)", agent: agent.id, text: "第 \($0) 条合成回报：" + String(repeating: "构建通过，等待评审。", count: 20),
                       occurredAt: now.addingTimeInterval(Double($0)), receivedAt: now.addingTimeInterval(Double($0)))
            }
        }
        return (store, agent, root)
    }

    /// Acceptance: start, finish, read and preparation each write at most 16 KB, on
    /// a 100-report and a 2000-report hot zone alike.
    func testStateOnlyChangesStayWithin16KBAt100And2000Reports() throws {
        for count in [100, 2000] {
            let (store, _, root) = try store(reports: count)
            defer { try? FileManager.default.removeItem(at: root) }
            try store.enqueue(store.snapshot.reports[count / 2].id)
            let job = try XCTUnwrap(store.snapshot.queue.first)
            func measure(_ label: String, _ change: () throws -> Void) throws {
                let before = store.writtenBytes
                try change()
                let written = store.writtenBytes - before
                XCTAssertGreaterThan(written, 0, "\(label) @\(count): the change was committed")
                XCTAssertLessThanOrEqual(written, Self.budget, "\(label) @\(count) reports wrote \(written) bytes")
            }
            try measure("开始") { try store.started(job) }
            try measure("准备完成") { try store.prepared(job, result: nil, text: "准备好的朗读文本。") }
            try measure("结束") { try store.finish(job, state: .played) }
            try measure("已读") { try store.markRead(job.reportID, true) }
        }
    }

    /// Acceptance: one new report (queued for automatic playback) writes at most its
    /// body plus 16 KB, independent of how many reports are stored.
    func testNewReportWritesAtMostItsBodyPlus16KBAt100And2000Reports() throws {
        for count in [100, 2000] {
            let (store, agent, root) = try store(reports: count)
            defer { try? FileManager.default.removeItem(at: root) }
            let text = String(repeating: "新的进度回报正文，包含较长的说明。", count: 1_000)
            let report = Report(nativeID: "new", agent: agent.id, text: text, occurredAt: now.addingTimeInterval(Double(count + 1)))
            let before = store.writtenBytes
            XCTAssertTrue(try store.receive(report, historical: false))
            let written = store.writtenBytes - before
            XCTAssertEqual(store.snapshot.queue.map(\.reportID), [report.id], "the automatic job is part of the measured write")
            XCTAssertLessThanOrEqual(written, text.utf8.count + Self.budget,
                                     "@\(count) reports: \(written) bytes for a \(text.utf8.count)-byte body")
        }
    }
}
