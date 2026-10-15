import Foundation

/// CLI source only. Reads copied native databases and a bounded transcript tail; never launches agy.
public enum AntigravitySource {
    public enum Failure: Error { case unsupported, unreadable, incomplete, conflictingRevision }
    public static func read(database: URL, scope: String, expectedSession: String? = nil) throws -> CodexBatch {
        let session = database.deletingPathExtension().lastPathComponent
        guard UUID(uuidString: session) != nil, expectedSession == nil || expectedSession == session else { throw Failure.unsupported }
        let root = database.deletingLastPathComponent().deletingLastPathComponent()
        let connection = SourceConnection(path: database.path, scope: scope, sessionID: session, source: "antigravity")
        let before = SourceReader.fingerprint(connection)
        guard let state = AntigravityNative.state(database: database, sessionID: session),
              let summary = AntigravityNative.summary(database: root.appendingPathComponent("conversation_summaries.db"), sessionID: session) else { throw Failure.unreadable }
        let identity = AgentIdentity(source: "antigravity", accountScope: scope, stableAgentID: session)
        // Only a settled terminal state plus the independently idle summary attests completion.
        guard state.terminalIndex == state.lastIndex, !state.waiting, summary.fullyIdle else { return CodexBatch(identity: identity, reports: []) }
        // ExecutorTerminationReason also includes EARLY_CONTINUE (7), TERMINAL_STEP_TYPE (8),
        // TERMINAL_CUSTOM_HOOK (9), and INJECTED_RESPONSE (10). These are supported
        // observations, not final answers. Unknown values still fail closed.
        guard [1, 2, 3, 4, 6, 7, 8, 9, 10, 11].contains(state.reason ?? -1) else { throw Failure.unsupported }
        guard state.reason == 4, state.lastStatus == 3, (state.error ?? "").isEmpty else { return CodexBatch(identity: identity, reports: []) }
        let transcript = root.appendingPathComponent("brain/\(session)/.system_generated/logs/transcript_full.jsonl")
        guard let rows = AntigravityNative.rows(transcript) else { throw Failure.unreadable }
        guard let row = rows.last(where: { $0["type"] as? String == "PLANNER_RESPONSE" }),
              row["step_index"] as? Int == state.lastIndex, row["status"] as? String == "DONE",
              (row["truncated_fields"] as? [String] ?? []).isEmpty,
              (row["tool_calls"] as? [[String: Any]] ?? []).isEmpty,
              let text = row["content"] as? String, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              let dateText = row["created_at"] as? String else { throw Failure.incomplete }
        let fractional = ISO8601DateFormatter(); fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        guard let date = fractional.date(from: dateText) ?? ISO8601DateFormatter().date(from: dateText) else { throw Failure.unsupported }
        guard before == SourceReader.fingerprint(connection) else { throw Failure.conflictingRevision }
        // Native step index is stable across reads; execution ID is diagnostic, not required for deduplication.
        var report = Report(nativeID: "step:\(state.lastIndex)", agent: identity, text: text, occurredAt: date, sourceStatus: "来源确认本轮结束且已空闲")
        let firstUser = rows.first { $0["type"] as? String == "USER_INPUT" }
        report.requirementContext = RequirementContext.text(firstUser?["content"])
        return CodexBatch(identity: identity, reports: [report])
    }
}
