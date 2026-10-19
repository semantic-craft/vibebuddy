import XCTest
@testable import SonoriCore

@MainActor final class LongRunningTests: XCTestCase {
    func testTwentyThousandReceiptsRetainNewestAndRotateBodies() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriStress-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json"), store = try InboxStore(url: url)
        let identities = ["codex", "cursor", "grok-bot-cache", "antigravity"].map { AgentIdentity(source: $0, accountScope: "fixture", stableAgentID: "synthetic") }
        for id in identities { try store.save(AgentProfile(id: id, name: id.source, voice: store.defaultVoice)) }
        store.isPinned = { _ in false }
        let start = Date(), before = store.persistence.bodyWrites
        let epoch = Date().addingTimeInterval(-30_000)
        for wave in 0..<20 {
            let reports = (0..<1000).map { n in
                let i = wave * 1000 + n
                return Report(nativeID: "r\(i)", agent: identities[i % 4], text: "Synthetic result \(i) " + String(repeating: "body ", count: 40), occurredAt: epoch.addingTimeInterval(Double(i)), receivedAt: epoch.addingTimeInterval(Double(i)))
            }
            XCTAssertEqual(try store.receive(reports, historical: { _ in true }), 1000)
            XCTAssertLessThanOrEqual(store.snapshot.reports.count, 2000)
            XCTAssertTrue(store.snapshot.queue.isEmpty)
            let generations = try FileManager.default.contentsOfDirectory(at: root, includingPropertiesForKeys: nil).filter { $0.lastPathComponent.contains(".bodies-") }
            XCTAssertEqual(generations.count, 1, "old body generations must rotate after every commit")
        }
        XCTAssertEqual(store.persistence.bodyWrites - before, 20, "one body commit per source batch")
        XCTAssertEqual(Set(store.snapshot.reports.map(\.nativeID)), Set((18_000..<20_000).map { "r\($0)" }))
        XCTAssertEqual(try InboxStore(url: url).snapshot.reports.count, 2000)
        let elapsed = Date().timeIntervalSince(start)
        XCTAssertLessThan(elapsed, 20, "20k receipts budget; failure must be investigated, not hidden")
        XCTAssertLessThan(store.persistence.bytesWritten, 40_000_000)
        print("RECEIPT_STRESS reports=20000 sources=4 waves=20 retained=2000 bodyCommits=20 seconds=\(elapsed) bytesWritten=\(store.persistence.bytesWritten)")
    }
    func testTwentyThousandFileAppendsAcrossCodexAndBotAdapters() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriAppendStress-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let codex = root.appendingPathComponent("source.jsonl")
        func row(_ type: String, _ payload: [String: Any]) throws -> Data {
            var data = try JSONSerialization.data(withJSONObject: ["type": type, "timestamp": "2026-10-14T00:00:00Z", "payload": payload]); data.append(10); return data
        }
        try row("session_meta", ["id": "fixture"]).write(to: codex)
        _ = try CodexSource.read(url: codex, scope: "fixture", expectedSession: "fixture")
        let prefix = "sand.client.slice.account.fixture"
        let bot = root.appendingPathComponent(BotCacheSource.encodeKey(prefix + ".transcript.replicas.bot") + ".blob")
        let roster = root.appendingPathComponent(BotCacheSource.encodeKey(prefix + ".roster.last-roster") + ".blob")
        try JSONSerialization.data(withJSONObject: ["value": ["rows": [["id": "bot", "name": "Fixture", "isGroup": false]]]]).write(to: roster)
        var entries: [[String: Any]] = []
        let stamp = Date().addingTimeInterval(-1).timeIntervalSince1970 * 1000
        let start = Date()
        var seen = Set<String>()
        for wave in 0..<10 {
            var data = Data()
            for n in 0..<1000 {
                let i = wave * 1000 + n
                data.append(try row("event_msg", ["type": "task_started", "turn_id": "t\(i)"]))
                data.append(try row("event_msg", ["type": "task_complete", "turn_id": "t\(i)", "last_agent_message": "Synthetic \(i)"]))
                entries.append(["id": "b\(i)", "kind": "send-message", "requestId": "fixture", "seq": i,
                    "timestampMs": stamp, "message": ["type": "text", "content": "Synthetic \(i)"]])
            }
            let handle = try FileHandle(forWritingTo: codex); try handle.seekToEnd(); try handle.write(contentsOf: data); try handle.close()
            try JSONSerialization.data(withJSONObject: ["value": ["entries": entries]]).write(to: bot, options: .atomic)
            let c = try CodexSource.read(url: codex, scope: "fixture", expectedSession: "fixture")
            let b = try BotCacheSource.read(url: bot)
            seen.formUnion(c.reports.map(\.id)); seen.formUnion(b.reports.map(\.id))
            XCTAssertEqual(seen.count, (wave + 1) * 2000, "No completion can disappear behind a burst larger than the tail window")
            XCTAssertEqual(b.reports.count, (wave + 1) * 1000)
        }
        let elapsed = Date().timeIntervalSince(start)
        XCTAssertLessThan(elapsed, 20, "20k actual adapter append budget")
        print("APPEND_STRESS completions=20000 sources=2 waves=10 missing=0 seconds=\(elapsed)")
    }
    func testBatchConflictIsAtomicAndDuplicatesDoNotRewrite() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriAtomic-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let id = AgentIdentity(source: "grok-bot-cache", accountScope: "fixture", stableAgentID: "bot")
        try store.save(AgentProfile(id: id, name: "Bot", voice: store.defaultVoice))
        let first = Report(nativeID: "a", agent: id, text: "original", occurredAt: .now)
        XCTAssertEqual(try store.receive([first, first], historical: { _ in true }), 1)
        let writes = store.persistence.manifestWrites
        XCTAssertEqual(try store.receive([first], historical: { _ in true }), 0)
        XCTAssertEqual(store.persistence.manifestWrites, writes)
        var conflict = first; conflict.text = "changed"
        let next = Report(nativeID: "b", agent: id, text: "new", occurredAt: .now)
        XCTAssertThrowsError(try store.receive([next, conflict], historical: { _ in false }))
        XCTAssertEqual(store.snapshot.reports.map(\.text), ["original"])
        XCTAssertTrue(store.snapshot.queue.isEmpty)
    }
    nonisolated func testCacheHardBoundAndIdentityAfterEviction() {
        let cache = BoundedCache<Int, String>(capacity: 64)
        for i in 0..<20_000 { cache.insert("v\(i)", for: i); XCTAssertLessThanOrEqual(cache.count, 64) }
        XCTAssertNil(cache.value(for: 0)); XCTAssertEqual(cache.value(for: 19_999), "v19999")
        let id = AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: "first")
        let original = id.dragToken
        for i in 0..<3000 { _ = AgentIdentity(source: "cursor", accountScope: "fixture", stableAgentID: "\(i)").dragToken }
        XCTAssertEqual(id.dragToken, original); XCTAssertEqual(AgentIdentity.fromDragToken(original), id)
    }
}
