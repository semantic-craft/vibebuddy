import XCTest
import Darwin
@testable import SonoriCore

final class BotCacheSourceTests: XCTestCase {
    func encoded(_ text: String) -> String {
        let alphabet = Array("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567")
        var output = "", bits = 0, buffer = 0
        for byte in text.utf8 {
            buffer = (buffer << 8) | Int(byte); bits += 8
            while bits >= 5 { bits -= 5; output.append(alphabet[(buffer >> bits) & 31]); buffer &= (1 << bits) - 1 }
        }
        if bits > 0 { output.append(alphabet[(buffer << (5 - bits)) & 31]) }
        return output
    }
    func write(_ value: [String: Any], to url: URL) throws {
        try JSONSerialization.data(withJSONObject: ["value":value]).write(to: url)
    }
    func fixture(account: String = "fixture-account") throws -> URL {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriBot-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let prefix = "sand.client.slice.account.\(account)"
        try write(["rows":[["id":"bot-a","name":"Same name","isGroup":false]]], to: root.appendingPathComponent(encoded(prefix + ".roster.last-roster") + ".blob"))
        let file = root.appendingPathComponent(encoded(prefix + ".transcript.replicas.bot-a") + ".blob")
        var entries: [[String: Any]] = [["kind":"message", "message":["type":"text", "content":"First task requirement"]], ["kind":"message", "message":["type":"text", "content":"Later task"]]]
        for (id,author,kind) in [("report","bot-a","send-message"),("user","user-a","send-message"),("thinking","bot-a","thinking")] {
            entries.append(["id":id,"kind":kind,"author":["id":author],"timestampMs":1_700_000_000_000,"message":["type":"text","content":id]])
        }
        entries.append(["id":"anonymous","kind":"send-message","timestampMs":1_700_000_000_000,"message":["type":"text","content":"must not infer author"]])
        try write(["entries":entries], to: file); return file
    }
    func testOnlyExplicitKnownBotMessagesAndStableIDs() throws {
        let file = try fixture(); defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        let batch = try BotCacheSource.read(url: file)
        XCTAssertEqual(batch.reports.map(\.text), ["report"])
        XCTAssertEqual(batch.reports[0].requirementContext, "First task requirement")
        XCTAssertEqual(batch.reports[0].sourceStatus, "Bot 消息回报 · 任务状态未知")
        XCTAssertEqual(batch.identity.stableAgentID, "bot-a")
        XCTAssertEqual(batch.reports[0].id, try BotCacheSource.read(url: file).reports[0].id)
    }
    func testNativeDirectDeliveryWithoutAuthorIsBoundOnlyByVerifiedRoster() throws {
        let file = try fixture(); defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        let row: [String: Any] = ["id":"native", "kind":"send-message", "requestId":"request", "seq":1,
            "timestampMs":1_700_000_000_000, "message":["type":"text", "content":"native notification"]]
        try write(["entries":[row]], to: file)
        XCTAssertEqual(try BotCacheSource.read(url: file).reports.map(\.text), ["native notification"])
        let roster = try BotCacheSource.context(file).roster
        try write(["rows":[["id":"bot-a","isGroup":true]]], to: roster)
        XCTAssertThrowsError(try BotCacheSource.read(url: file))
    }
    func testAccountIsolationAndIdentityMismatch() throws {
        let first = try fixture(); let second = try fixture(account: "another-account")
        defer { try? FileManager.default.removeItem(at: first.deletingLastPathComponent()); try? FileManager.default.removeItem(at: second.deletingLastPathComponent()) }
        let a = try BotCacheSource.read(url: first); let b = try BotCacheSource.read(url: second)
        XCTAssertNotEqual(a.identity, b.identity); XCTAssertNotEqual(a.reports[0].id, b.reports[0].id)
        XCTAssertThrowsError(try BotCacheSource.read(url: second, expectedIdentity: a.identity))
    }
    func testMissingRosterFailsClosed() throws {
        let file = try fixture(); defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        let context = try BotCacheSource.context(file)
        try FileManager.default.removeItem(at: context.roster)
        XCTAssertThrowsError(try BotCacheSource.read(url: file))
    }
    func testSelectedCacheCanReadWithDirectoryTraversalOnly() throws {
        let file = try fixture()
        let root = file.deletingLastPathComponent()
        defer {
            try? FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: root.path)
            try? FileManager.default.removeItem(at: root)
        }
        let before = BotCacheSource.fingerprint(file)
        // The selected transcript and its named roster are readable, while listing
        // other account files in the parent directory is not permitted.
        try FileManager.default.setAttributes([.posixPermissions: 0o111], ofItemAtPath: root.path)
        XCTAssertEqual(BotCacheSource.fingerprint(file), before)
        XCTAssertEqual(try BotCacheSource.read(url: file).reports.map(\.text), ["report"])
    }
    func testIgnoredCacheMetadataDoesNotExpandIntoResidentObjectGraph() throws {
        let file = try fixture()
        defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        try autoreleasepool {
            // A single valid 7.6 MiB cache, below the existing 8 MiB cap. Build
            // bytes directly so setup never constructs the discarded object graph.
            let ignored = String(repeating: "[0],", count: 2_000_000).dropLast()
            let json = "{\"value\":{\"unusedMetadata\":[\(ignored)],\"entries\":[{\"kind\":\"message\",\"message\":{\"type\":\"text\",\"content\":\"Original requirement\"}},{\"id\":\"kept\",\"kind\":\"send-message\",\"author\":{\"id\":\"bot-a\"},\"timestampMs\":1700000000000,\"message\":{\"type\":\"text\",\"content\":\"Original report\"}}]}}"
            try Data(json.utf8).write(to: file)
        }
        func footprint() throws -> UInt64 {
            var usage = rusage_info_v4()
            let result = withUnsafeMutablePointer(to: &usage) { pointer in
                pointer.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(getpid(), RUSAGE_INFO_V4, $0) }
            }
            XCTAssertEqual(result, 0)
            return usage.ri_phys_footprint
        }
        let baseline = try footprint()
        let batch = try BotCacheSource.read(url: file)
        XCTAssertEqual(batch.identity.stableAgentID, "bot-a")
        XCTAssertEqual(batch.reports.map(\.text), ["Original report"])
        XCTAssertEqual(batch.reports.first?.requirementContext, "Original requirement")
        let after = try footprint()
        let growth = after > baseline ? after - baseline : 0
        print("IGNORED_CACHE_MEMORY growthMiB=\(Double(growth) / 1_048_576)")
        XCTAssertLessThanOrEqual(growth, HealthThresholds.standard.footprintGrowthPerHour,
                                "Unused cache fields must not amplify a bounded read beyond the existing 50 MiB budget")
    }

    func testCompletedSourceReadsDoNotAccumulateDiscardedLargeJSONValues() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriReadMemory-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let prefix = "sand.client.slice.account.fixture-memory"
        let files = try autoreleasepool { () throws -> [URL] in
            let bots = (0..<10).map { "bot-\($0)" }
            try write(["rows": bots.map { ["id": $0, "isGroup": false] }],
                      to: root.appendingPathComponent(encoded(prefix + ".roster.last-roster") + ".blob"))
            // Each valid cache stays below the production 8 MiB limit. The large,
            // unneeded value must not survive ten completed reads in one sweep.
            let padding = String(repeating: "x", count: 7 * 1024 * 1024)
            return try bots.map { bot in
                let file = root.appendingPathComponent(encoded(prefix + ".transcript.replicas." + bot) + ".blob")
                try write(["padding": padding, "entries": [["id": "report", "kind": "send-message",
                    "author": ["id": bot], "timestampMs": 1_700_000_000_000,
                    "message": ["type": "text", "content": "report"]]]], to: file)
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
        for (index, file) in files.enumerated() {
            let connection = SourceConnection(path: file.path, scope: try BotCacheSource.contextScope(file),
                                              sessionID: "bot-\(index)", source: "grok-bot-cache")
            XCTAssertEqual(try SourceReader.read(connection).reports.map(\.text), ["report"])
            peak = max(peak, try footprint())
        }
        let growth = peak - baseline
        print("SOURCE_READ_MEMORY growthMiB=\(Double(growth) / 1_048_576)")
        XCTAssertLessThanOrEqual(growth, HealthThresholds.standard.footprintGrowthPerHour,
                                "Completed reads must release discarded JSON within the existing 50 MiB budget")
    }
    func testExplicitRosterDepartmentIsUsedWithoutDiscoveringNewBots() throws {
        let file = try fixture(); defer { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
        let roster = try BotCacheSource.context(file).roster
        try write(["rows": [["id": "bot-a", "name": "Same name", "isGroup": false, "groupId": "engineering"], ["id": "engineering", "name": "开发部", "isGroup": true]]], to: roster)
        XCTAssertEqual(try BotCacheSource.read(url: file).department, "开发部")
        XCTAssertEqual(try BotCacheSource.read(url: file).identity.stableAgentID, "bot-a")
        try write(["rows": [["id": "bot-a", "isGroup": false], ["name": "未知组", "isGroup": true]]], to: roster)
        XCTAssertNil(try BotCacheSource.read(url: file).department)
    }
    func testRealBotCacheReadOnly() throws {
        guard let path = ProcessInfo.processInfo.environment["SONORI_BOT_ACCEPTANCE_PATH"] else { throw XCTSkip("Opt-in selected Bot cache") }
        let file = URL(fileURLWithPath: path)
        let before = try Data(contentsOf: file)
        let batch = try BotCacheSource.read(url: file)
        XCTAssertFalse(batch.reports.isEmpty)
        XCTAssertEqual(before, try Data(contentsOf: file))
        print("BOT_CACHE_OBSERVATION reports=\(batch.reports.count) source_unchanged=true task_status=unknown")
    }
}
