import Foundation
import SonoriCore

@MainActor enum SourceSmokeAcceptance {
    static func run(model: AppModel) async -> [String: Bool] {
        var checks: [String: Bool] = [:]
        // Only the isolated app's temporary fixture home, never the user's source directories.
        let temporary = FileManager.default.temporaryDirectory.resolvingSymlinksInPath().path + "/"
        guard ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), model.sourceRoots.home.path.hasPrefix(temporary) else { return ["sourceFixtureIsolation": false] }
        checks["sourceFixtureIsolation"] = true
        do {
            let file = model.sourceRoots.directory(.codex).appendingPathComponent("smoke.jsonl")
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            func contents(_ turns: [String]) throws -> Data {
                var rows: [[String: Any]] = [["type": "session_meta", "payload": ["id": "source-smoke"]]]
                for turn in turns {
                    for event in ["task_started", "task_complete"] {
                        rows.append(["type": "event_msg", "timestamp": "2026-10-12T00:00:00Z", "payload": ["type": event, "turn_id": turn, "last_agent_message": "Source smoke fixture \(turn)"]])
                    }
                }
                return try rows.reduce(into: Data()) { data, row in data.append(try JSONSerialization.data(withJSONObject: row)); data.append(10) }
            }
            try contents(["initial"]).write(to: file)
            let before = model.store.snapshot.reports.count
            model.setAutomaticDiscovery(true); await model.refreshCandidates()
            checks["sourceDiscoveryDoesNotReceive"] = model.candidates.count == 1 && model.store.snapshot.reports.count == before && model.store.snapshot.connections.isEmpty
            await model.confirmCandidates(Set(model.candidates.map(\.id))); await model.poll()
            checks["sourceConfirmedBaselineSilent"] = model.store.snapshot.reports.count == before + 1 && model.store.snapshot.queue.isEmpty && model.store.snapshot.connections.count == 1
            model.setSourceEnabled(.codex, false)
            try contents(["initial", "paused"]).write(to: file); await model.poll()
            checks["sourceSwitchStopsReceiving"] = model.store.snapshot.reports.count == before + 1 && model.store.snapshot.connections.allSatisfy { model.connectionState($0) == .disabled }
            model.setSourceEnabled(.codex, true); await model.poll()
            checks["sourceResumeSilent"] = model.store.snapshot.reports.count == before + 2 && model.store.snapshot.queue.isEmpty
            if let connection = model.store.snapshot.connections.first { model.disconnect(connection) }
            try contents(["initial", "paused", "disconnected"]).write(to: file); await model.poll()
            checks["sourceDisconnectStopsReceiving"] = model.store.snapshot.connections.isEmpty && model.store.snapshot.reports.count == before + 2
            model.setAutomaticDiscovery(false)
            checks["sourceDiscoveryOffClearsCandidates"] = model.candidates.isEmpty
        } catch { checks["sourceFixtureFlow"] = false }
        return checks
    }
}
