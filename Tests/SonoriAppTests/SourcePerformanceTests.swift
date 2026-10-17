import XCTest
import Darwin
import SonoriCore
@testable import SonoriApp

@MainActor final class SourcePerformanceTests: XCTestCase {
    func testDuplicateSessionTitleRefreshStaysWithinMainThreadStallBudget() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriNames-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let now = Date()
        let agents = (0..<600).map { index in
            var profile = AgentProfile(id: AgentIdentity(source: "codex", accountScope: "fixture:\(index % 2)",
                stableAgentID: String(format: "session-%08d", index)), name: "项目 · 会话", voice: store.defaultVoice)
            profile.overridesDefaults = false
            profile.joinedAt = now
            return profile
        }
        try store.update { state in
            state.agents = agents
            state.reports = (0..<2000).map { index in
                Report(nativeID: "report-\(index)", agent: agents[index % agents.count].id,
                       text: "fixture", occurredAt: now, receivedAt: now)
            }
        }
        let model = AppModel(store: store, startMonitoring: false,
                             voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()),
                             sourceRoots: SourceRoots(home: root))
        let start = ContinuousClock.now
        let names = agents.map { model.displayName($0) }
        let duration = (ContinuousClock.now - start).components
        let seconds = Double(duration.seconds) + Double(duration.attoseconds) / 1e18
        XCTAssertEqual(Set(names).count, agents.count, "Duplicate titles must remain distinguishable across accounts and sessions")
        XCTAssertLessThan(seconds, HeartbeatJudge.stallThreshold,
                          "Refreshing retained duplicate titles must not block the main actor for a heartbeat stall")
        print("LINEUP_REFRESH seconds=\(seconds) sessions=\(agents.count)")
    }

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
    /// #140: 300 synthetic Codex connections after a restart; 10 are appended every 3 s round, the
    /// other 290 have been quiet for two days and are listed by discovery. Rounds run continuously
    /// (no offline gap); the minute measured starts once every pre-#140 idle check is due.
    func testMostlyQuietConnectionsReadFarFewerFingerprintsPerMinute() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriActivity-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let roots = SourceRoots(home: root, localScope: "fixture")
        let directory = roots.directory(.codex)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let storeURL = root.appendingPathComponent("inbox.json")
        let written = try InboxStore(url: storeURL)
        var files: [URL] = []
        let connections = try (0..<300).map { i in
            let url = directory.appendingPathComponent("session-\(i).jsonl")
            try Data("{\"type\":\"session_meta\",\"payload\":{\"id\":\"s\(i)\"}}\n".utf8).write(to: url)
            // Both groups predate the saved inbox, so the restart adopts them without parsing.
            let quiet: TimeInterval = i < 10 ? 5 * 60 : 2 * 24 * 60 * 60
            try FileManager.default.setAttributes([.modificationDate: Date().addingTimeInterval(-quiet)], ofItemAtPath: url.path)
            files.append(url)
            return SourceConnection(path: url.path, scope: roots.scope(.codex), sessionID: "s\(i)", source: "codex")
        }
        let voice = written.defaultVoice
        try written.update { state in
            state.agents = connections.map { AgentProfile(id: $0.identity, name: $0.sessionID, voice: voice) }
            state.connections = connections
            // Discovery lists the files; nothing is attached automatically.
            var prefs = SourcePreferences(); prefs.automaticDiscovery = true
            prefs.autoReceive = Dictionary(uniqueKeysWithValues: SourceKind.allCases.map { ($0.rawValue, false) })
            state.sourcePreferences = prefs
        }
        written.flush()
        let store = try InboxStore(url: storeURL)
        let fingerprints = Counter()
        let monitor = FileSourceMonitor(store: store, sourceRoots: roots,
            sourceRead: { c, _ in CodexBatch(identity: c.identity, reports: []) },
            sourceFingerprint: { c in fingerprints.add(); return SourceReader.fingerprint(c) })
        await monitor.refreshCandidates()
        XCTAssertEqual(monitor.candidates.count, 300)
        let start = Date()
        await monitor.poll(now: start)
        var perMinute = 0
        for round in 1...39 {
            for url in files.prefix(10) {
                let handle = try FileHandle(forWritingTo: url); defer { try? handle.close() }
                try handle.seekToEnd(); try handle.write(contentsOf: Data("{}\n".utf8))
            }
            let before = fingerprints.value
            await monitor.poll(now: start.addingTimeInterval(Double(round) * 3))
            if round >= 20 { perMinute += fingerprints.value - before } // t = 60…117 s
        }
        print("SOURCE_ACTIVITY {\"connections\":300,\"active\":10,\"roundsMeasured\":20,\"fingerprintReadsPerMinute\":\(perMinute)}")
        // Pre-#140 this minute reads 490: the 290 quiet files once (60 s idle check) plus
        // 10 active × 20 rounds. Dormant files read nothing, leaving 10 × 20 = 200.
        XCTAssertLessThanOrEqual(perMinute, 200, "Only the 10 active connections may be fingerprinted")
        XCTAssertGreaterThanOrEqual(perMinute, 200, "Every active connection is still checked every 3 s round")
    }
}
