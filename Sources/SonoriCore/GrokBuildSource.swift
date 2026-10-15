import Foundation
import CryptoKit

/// Grok Build CLI (`grok`) sessions: `~/.grok/sessions/<percent-encoded cwd>/<session uuid>/chat_history.jsonl`.
/// Read-only. Only `chat_history.jsonl` and the sibling `summary.json` are read; auth, config,
/// prompts and the search database are never opened.
///
/// Rows carry `type`: `system`, `user`, `reasoning`, `assistant` (optional `tool_calls`), `tool_result`.
/// Unknown types are skipped so format additions do not break the source. A turn is complete when
/// the last conversational row is an `assistant` row without tool calls and with text.
public enum GrokBuildSource {
    public enum Failure: Error { case unsupportedPath, malformed, tooLarge, changedIdentity, concurrentWrite }
    public static let transcriptName = "chat_history.jsonl"

    public static func identity(url: URL, scope: String) throws -> AgentIdentity {
        let session = url.deletingLastPathComponent()
        let workspace = session.deletingLastPathComponent()
        let sessions = workspace.deletingLastPathComponent()
        let id = session.lastPathComponent
        guard url.lastPathComponent == transcriptName, UUID(uuidString: id) != nil, !workspace.lastPathComponent.hasPrefix("."),
              sessions.lastPathComponent == "sessions", sessions.deletingLastPathComponent().lastPathComponent == ".grok",
              SourceDiscovery.isRegularFile(url), [session, workspace, sessions].allSatisfy(SourceDiscovery.isDirectory) else { throw Failure.unsupportedPath }
        return AgentIdentity(source: SourceKind.grokBuild.rawValue, accountScope: scope + ":" + workspace.lastPathComponent, stableAgentID: id.lowercased())
    }

    public static func read(url: URL, scope: String, expectedIdentity: AgentIdentity? = nil) throws -> CodexBatch {
        let identity = try identity(url: url, scope: scope)
        if let expectedIdentity, expectedIdentity != identity { throw Failure.changedIdentity }
        let before = SourceReader.revision(url)
        let window = try TranscriptTail.read(url)
        let data = window.data
        guard before == SourceReader.revision(url) else { throw Failure.concurrentWrite }
        return try parse(data, identity: identity, displayName: displayName(session: url.deletingLastPathComponent()), byteOffset: window.offset)
    }

    /// Display title from `summary.json` (`session_summary`, else the cwd's last component).
    static func displayName(session: URL) -> String? {
        let url = session.appendingPathComponent("summary.json")
        guard SourceDiscovery.isRegularFile(url), let data = try? Data(contentsOf: url), data.count < 1_000_000,
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
        if let summary = (object["session_summary"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines), !summary.isEmpty { return String(summary.prefix(120)) }
        if let cwd = (object["info"] as? [String: Any])?["cwd"] as? String, !cwd.isEmpty { return URL(fileURLWithPath: cwd).lastPathComponent }
        return nil
    }

    /// Preserve the existing UUIDv7 session-time behavior; other UUID versions have no
    /// embedded time. Their zero sentinel must be explicitly marked unknown by the caller.
    static func sessionStart(_ id: String) -> Date {
        let hex = id.replacingOccurrences(of: "-", with: "")
        guard hex.count == 32, hex[hex.index(hex.startIndex, offsetBy: 12)] == "7",
              let ms = UInt64(hex.prefix(12), radix: 16) else { return Date(timeIntervalSince1970: 0) }
        return Date(timeIntervalSince1970: Double(ms) / 1000)
    }

    public static func parse(_ data: Data, identity: AgentIdentity, displayName: String? = nil, byteOffset: UInt64? = nil) throws -> CodexBatch {
        let lines = data.split(separator: 10).filter { !$0.allSatisfy { $0 == 32 || $0 == 13 || $0 == 9 } }
        var firstUser: String?
        var last: [String: Any]?
        var messages = 0
        var lastOffset: UInt64 = 0
        for (index, line) in lines.enumerated() {
            guard let row = (try? JSONSerialization.jsonObject(with: Data(line))) as? [String: Any] else {
                // A partially written final line is retried on the next poll.
                if index == lines.count - 1, data.last != 10 { return CodexBatch(identity: identity, reports: [], displayName: displayName) }
                throw Failure.malformed
            }
            switch row["type"] as? String {
            case "user":
                messages += 1; last = row; lastOffset = (byteOffset ?? 0) + UInt64(line.startIndex)
                // Synthetic reminders are injected context, not the user's request.
                if firstUser == nil, row["synthetic_reason"] == nil, row["prompt_index"] != nil {
                    firstUser = RequirementContext.text(row["content"])
                }
            case "assistant", "tool_result":
                messages += 1; last = row; lastOffset = (byteOffset ?? 0) + UInt64(line.startIndex)
            default: continue // system, reasoning and future record types
            }
        }
        guard let last, last["type"] as? String == "assistant", ((last["tool_calls"] as? [Any]) ?? []).isEmpty else {
            return CodexBatch(identity: identity, reports: [], displayName: displayName)
        }
        let text: String
        if let string = last["content"] as? String { text = string }
        else { text = ((last["content"] as? [[String: Any]]) ?? []).filter { $0["type"] as? String == "text" }.compactMap { $0["text"] as? String }.joined(separator: "\n") }
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return CodexBatch(identity: identity, reports: [], displayName: displayName) }
        let hash = SHA256.hash(data: Data(text.utf8)).map { String(format: "%02x", $0) }.joined()
        let nativeID = byteOffset.map { _ in "byte:\(lastOffset):\(hash)" } ?? "msg:\(messages):\(hash)"
        var report = Report(nativeID: nativeID, agent: identity, text: text, occurredAt: sessionStart(identity.stableAgentID),
                            sourceStatus: "Grok Build 最后一条 assistant 无工具调用（本轮结束）")
        report.sourceTimeUnknown = report.occurredAt == Date(timeIntervalSince1970: 0) ? true : nil
        report.requirementContext = (byteOffset ?? 0) == 0 ? firstUser : nil
        return CodexBatch(identity: identity, reports: [report], displayName: displayName)
    }
}
