import Foundation
import CryptoKit

/// Only agent-transcripts/<uuid>/<uuid>.jsonl. No hooks, chats or IDE database access.
public enum CursorSource {
    public enum Failure: Error { case unsupportedPath, malformed, tooLarge, changedIdentity, concurrentWrite }
    public static func identity(url: URL, scope: String) throws -> AgentIdentity {
        let sessionDirectory = url.deletingLastPathComponent()
        let transcripts = sessionDirectory.deletingLastPathComponent()
        let workspace = transcripts.deletingLastPathComponent()
        let id = url.deletingPathExtension().lastPathComponent
        guard url.pathExtension == "jsonl", UUID(uuidString: id) != nil, sessionDirectory.lastPathComponent == id,
              transcripts.lastPathComponent == "agent-transcripts", workspace.deletingLastPathComponent().lastPathComponent == "projects",
              workspace.deletingLastPathComponent().deletingLastPathComponent().lastPathComponent == ".cursor", SourceDiscovery.isRegularFile(url),
              [sessionDirectory, transcripts, workspace, workspace.deletingLastPathComponent(), workspace.deletingLastPathComponent().deletingLastPathComponent()].allSatisfy(SourceDiscovery.isDirectory) else { throw Failure.unsupportedPath }
        return AgentIdentity(source: "cursor", accountScope: scope + ":" + workspace.lastPathComponent, stableAgentID: id)
    }
    public static func read(url: URL, scope: String, expectedIdentity: AgentIdentity? = nil, now: Date = .now) throws -> CodexBatch {
        // Stored scopes already include the workspace; reconstruct only for an initial attachment.
        let identity = try identity(url: url, scope: scope)
        let resolved = expectedIdentity ?? identity
        if let expectedIdentity {
            guard expectedIdentity.source == "cursor", expectedIdentity.stableAgentID == identity.stableAgentID,
                  expectedIdentity.accountScope == identity.accountScope else { throw Failure.changedIdentity }
        }
        let before = SourceReader.revision(url)
        let modified = try url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate ?? now
        let handle = try FileHandle(forReadingFrom: url); defer { try? handle.close() }
        let limit = 64 * 1024 * 1024
        let data = try handle.read(upToCount: limit + 1) ?? Data()
        guard data.count <= limit else { throw Failure.tooLarge }
        guard before == SourceReader.revision(url) else { throw Failure.concurrentWrite }
        return try parse(data, identity: resolved, modifiedAt: modified, now: now)
    }
    /// Rows without `role` are Cursor bookkeeping (e.g. `{"type":"turn_ended"}`, added in 2026-10).
    /// They are skipped rather than rejected; a trailing `turn_ended` is an explicit end-of-turn
    /// signal that replaces the 30-second quiet heuristic.
    public static func parse(_ data: Data, identity: AgentIdentity, modifiedAt: Date, now: Date) throws -> CodexBatch {
        let lines = data.split(separator: 10).filter { !$0.allSatisfy { $0 == 32 || $0 == 13 || $0 == 9 } }
        var firstUser: String?
        var sawUser = false
        var last: [String: Any]?
        var turnEnded = false
        // Native IDs count message rows only, so a later `turn_ended` marker keeps the same report ID.
        var messages = 0
        for (index, line) in lines.enumerated() {
            guard let row = (try? JSONSerialization.jsonObject(with: Data(line))) as? [String: Any] else {
                if index == lines.count - 1, data.last != 10 { return CodexBatch(identity: identity, reports: []) }
                throw Failure.malformed
            }
            guard row["role"] is String else {
                // Unknown record types are tolerated; only a role-less marker after the last message ends a turn.
                turnEnded = row["type"] as? String == "turn_ended"
                continue
            }
            turnEnded = false; messages += 1
            if !sawUser, row["role"] as? String == "user" {
                sawUser = true
                firstUser = RequirementContext.text((row["message"] as? [String: Any])?["content"])
            }
            last = row
        }
        guard turnEnded || now.timeIntervalSince(modifiedAt) >= 30 else { return CodexBatch(identity: identity, reports: [], retryAfter: modifiedAt.addingTimeInterval(30)) }
        guard let last, last["role"] as? String == "assistant", let message = last["message"] as? [String: Any],
              let content = message["content"] as? [[String: Any]] else { return CodexBatch(identity: identity, reports: []) }
        // Tool-only rows are not narrated as completions.
        let text = content.filter { $0["type"] as? String == "text" }.compactMap { $0["text"] as? String }.joined(separator: "\n")
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return CodexBatch(identity: identity, reports: []) }
        let hash = SHA256.hash(data: Data(text.utf8)).map { String(format: "%02x", $0) }.joined()
        // File mtime changes on subsequent appends; preserve a stable source timestamp per report.
        let fractional = ISO8601DateFormatter(); fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let date = (last["timestamp"] as? String).flatMap { fractional.date(from: $0) ?? ISO8601DateFormatter().date(from: $0) } ?? Date(timeIntervalSince1970: 0)
        var report = Report(nativeID: "line:\(messages):\(hash)", agent: identity, text: text, occurredAt: date, sourceStatus: "Cursor 最后一条 assistant 且文件静止 30 秒（推定本轮结束）")
        report.requirementContext = firstUser
        return CodexBatch(identity: identity, reports: [report])
    }
}
