import XCTest
import Darwin
import SonoriCore
@testable import SonoriApp

@MainActor final class SourcePerformanceTests: XCTestCase {
    private func usage() throws -> rusage_info_v4 {
        var value = rusage_info_v4()
        let result = withUnsafeMutablePointer(to: &value) { pointer in
            pointer.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(getpid(), RUSAGE_INFO_V4, $0) }
        }
        XCTAssertEqual(result, 0, "Kernel counters must be available, never substitute loop counts")
        return value
    }
    private func cpuSeconds() -> Double {
        var value = rusage(); XCTAssertEqual(getrusage(RUSAGE_SELF, &value), 0)
        return Double(value.ru_utime.tv_sec + value.ru_stime.tv_sec) + Double(value.ru_utime.tv_usec + value.ru_stime.tv_usec) / 1e6
    }
    func testSyntheticPollingBudget() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriPerf-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let connections = try (0..<300).map { i in
            let url = root.appendingPathComponent("session-\(i).jsonl")
            try Data("synthetic-only\n".utf8).write(to: url)
            return SourceConnection(path: url.path, scope: "fixture", sessionID: "s\(i)", source: "codex")
        }
        try store.update { $0.connections = connections }
        let reads = Counter()
        let model = AppModel(store: store, startMonitoring: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()),
            sourceRoots: SourceRoots(home: root, localScope: "fixture"), sourceRead: { c, _ in
                reads.add(); return CodexBatch(identity: c.identity, reports: [])
            })
        await model.poll()
        XCTAssertEqual(reads.value, 300)
        let before = try usage(), cpuBefore = cpuSeconds(), start = Date()
        var times: [Double] = []
        for _ in 0..<30 {
            let tick = Date(); await model.poll(); times.append(Date().timeIntervalSince(tick))
            try await Task.sleep(for: .milliseconds(100))
        }
        let after = try usage(), elapsed = Date().timeIntervalSince(start)
        let cpu = cpuSeconds() - cpuBefore
        let p95 = times.sorted()[28]
        XCTAssertEqual(reads.value, 300, "Unchanged fixtures must not be parsed again")
        XCTAssertLessThan(cpu, 1, "300 connections / 30 polls CPU budget")
        XCTAssertLessThan(p95, 0.1, "p95 poll must stay below 100 ms")
        let result: [String: Any] = ["fixture": "300 files, 30 polls, 100ms sleep; priming excluded", "cpuSeconds": cpu,
            "wallSeconds": elapsed, "cpuPercentOfOneCore": cpu / elapsed * 100, "pollP95Seconds": p95,
            "interruptWakeups": after.ri_interrupt_wkups - before.ri_interrupt_wkups,
            "packageIdleWakeups": after.ri_pkg_idle_wkups - before.ri_pkg_idle_wkups,
            "residentBytes": after.ri_resident_size, "readCalls": reads.value]
        print("SOURCE_PERF " + String(decoding: try JSONSerialization.data(withJSONObject: result, options: [.sortedKeys]), as: UTF8.self))
    }
}
