import Foundation

public enum CodexSourceFailure: Error { case tooLarge, malformed, missingIdentity, changedIdentity }
public struct CodexBatch: Sendable {
    public let identity: AgentIdentity
    public let reports: [Report]
    /// Re-read an unchanged source at this deadline (e.g. Cursor settling). Nil waits for a revision.
    public let retryAfter: Date?
    public let department: String?
    public let displayName: String?
    public init(identity: AgentIdentity, reports: [Report], displayName: String? = nil, department: String? = nil, retryAfter: Date? = nil) {
        self.identity = identity; self.reports = reports; self.displayName = displayName; self.department = department; self.retryAfter = retryAfter
    }
}

/// Read-only, opt-in rollout adapter. No hooks, auth files, app-server or source mutation.
public enum CodexSource {
    public static func read(url: URL, scope: String, expectedSession: String? = nil) throws -> CodexBatch {
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        let limit = 64 * 1024 * 1024
        let data = try handle.read(upToCount: limit + 1) ?? Data()
        guard data.count <= limit else { throw CodexSourceFailure.tooLarge }
        return try parse(data, scope: scope, expectedSession: expectedSession)
    }
    public static func parse(_ data: Data, scope: String, expectedSession: String? = nil) throws -> CodexBatch {
        // An unterminated final record is an append in progress, never a completion.
        let lines = data.split(separator: 10, omittingEmptySubsequences: false).dropLast()
        var identity: AgentIdentity?
        var starts: [String: Date] = [:]
        var aborted = Set<String>()
        var currentTurn: String?
        var reports: [Report] = []
        var firstUser: String?
        var sawUser = false
        var sessionTitle: String?
        var firstUserTitle: String?
        var project: String?
        let fractional = ISO8601DateFormatter(); fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let plain = ISO8601DateFormatter()
        for line in lines where !line.isEmpty {
            guard let root = try? JSONSerialization.jsonObject(with: Data(line)) as? [String: Any],
                  let type = root["type"] as? String, let payload = root["payload"] as? [String: Any] else { continue }
            if type == "session_meta" {
                guard let session = payload["id"] as? String, !session.isEmpty else { throw CodexSourceFailure.missingIdentity }
                if let expectedSession, session != expectedSession { throw CodexSourceFailure.changedIdentity }
                if let identity, identity.stableAgentID != session { throw CodexSourceFailure.changedIdentity }
                identity = AgentIdentity(source: "codex", accountScope: scope, stableAgentID: session)
                sessionTitle = CodexSessionName.userMessage(payload["name"] as? String)
                    ?? CodexSessionName.userMessage(payload["title"] as? String)
                if let cwd = payload["cwd"] as? String, cwd.hasPrefix("/") {
                    project = URL(fileURLWithPath: cwd).lastPathComponent
                }
            }
            if !sawUser, type == "event_msg", payload["type"] as? String == "user_message" {
                sawUser = true; firstUser = RequirementContext.bounded(payload["message"] as? String)
            }
            if !sawUser, type == "response_item", payload["role"] as? String == "user" {
                sawUser = true; firstUser = RequirementContext.text(payload["content"])
            }
            if firstUserTitle == nil {
                if type == "event_msg", payload["type"] as? String == "user_message" {
                    firstUserTitle = CodexSessionName.userMessage(payload["message"] as? String)
                } else if type == "response_item", payload["role"] as? String == "user" {
                    let content = payload["content"]
                    let text = content as? String ?? (content as? [[String: Any]])?
                        .filter { ["text", "input_text"].contains($0["type"] as? String ?? "") }
                        .compactMap { $0["text"] as? String }.joined(separator: "\n")
                    firstUserTitle = CodexSessionName.userMessage(text)
                }
            }
            guard type == "event_msg" else { continue }
            let event = payload["type"] as? String
            let turn = payload["turn_id"] as? String
            let dateText = root["timestamp"] as? String ?? ""
            let date = fractional.date(from: dateText) ?? plain.date(from: dateText)
            if event == "task_started", let turn, let date { starts[turn] = date; currentTurn = turn }
            if event == "turn_aborted", let abortedTurn = turn ?? currentTurn { aborted.insert(abortedTurn) }
            guard event == "task_complete" else { continue }
            guard let identity, let turn, !turn.isEmpty, let start = starts[turn], let date, date >= start,
                  let text = payload["last_agent_message"] as? String, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { continue }
            if aborted.contains(turn) { continue }
            var report = Report(nativeID: turn, agent: identity, text: text, occurredAt: date, sourceStatus: "来源报告本轮完成")
            report.requirementContext = firstUser
            reports.append(report)
        }
        guard let identity else { throw CodexSourceFailure.missingIdentity }
        return CodexBatch(identity: identity, reports: reports.filter { !aborted.contains($0.nativeID) },
            displayName: CodexSessionName.displayName(title: sessionTitle ?? firstUserTitle, project: project))
    }
}

/// Display-only cleanup; report requirement context and source identity stay unchanged.
public enum CodexSessionName {
    public static func userMessage(_ value: String?) -> String? {
        guard var text = value?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty else { return nil }
        // Codex can put instructions and environment in separate user records or before
        // the real request in one record. Only remove recognized leading wrappers.
        while !text.isEmpty {
            if text.hasPrefix("# AGENTS.md instructions") {
                guard let end = text.range(of: "</INSTRUCTIONS>") else { return nil }
                text = String(text[end.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
                continue
            }
            let tags = ["INSTRUCTIONS", "environment_context", "permissions instructions", "collaboration_mode"]
            guard let tag = tags.first(where: { text.hasPrefix("<\($0)>") }) else { break }
            guard let end = text.range(of: "</\(tag)>") else { return nil }
            text = String(text[end.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        let result = text.split(whereSeparator: { $0.isWhitespace }).joined(separator: " ")
        return result.isEmpty ? nil : result
    }

    public static func displayName(title: String?, project: String? = nil) -> String {
        if let title = userMessage(title) {
            return String(title.prefix(24)) + (title.count > 24 ? "…" : "")
        }
        return "\(project.flatMap { $0.isEmpty || $0 == "/" ? nil : $0 } ?? "项目") · 会话"
    }
}
