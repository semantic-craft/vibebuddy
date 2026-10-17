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
        // Identity metadata is a separate bounded discovery read; transcript
        // history itself is restricted to the last 128 KiB.
        let before = SourceReader.revision(url)
        let session = try SourceDiscovery.readCodexSession(url)
        if let expectedSession, session != expectedSession { throw CodexSourceFailure.changedIdentity }
        let window = try TranscriptTail.read(url)
        guard before == SourceReader.revision(url) else { throw CodexSourceFailure.malformed }
        return try parse(window.data, scope: scope, expectedSession: session, tailIdentity: window.truncated ? session : nil)
    }

    private static let typeMarker = Array(#""type":""#.utf8)
    /// The top-level record type when it appears within the first 160 bytes, else nil.
    static func recordType(_ line: Data.SubSequence) -> String? {
        let head = line.prefix(160)
        guard head.first == UInt8(ascii: "{"), let range = head.firstRange(of: typeMarker) else { return nil }
        // Only a top-level key: nothing but the timestamp may precede it.
        let before = head[head.startIndex..<range.lowerBound]
        guard !before.contains(UInt8(ascii: "[")), before.filter({ $0 == UInt8(ascii: "{") }).count == 1 else { return nil }
        let rest = head[range.upperBound...]
        guard let end = rest.firstIndex(of: UInt8(ascii: "\"")) else { return nil }
        return String(decoding: rest[rest.startIndex..<end], as: UTF8.self)
    }
    /// Display name from the head of a transcript only (session meta and first user
    /// message), for sessions adopted at launch without a full read.
    public static func displayName(url: URL, scope: String, expectedSession: String) -> String? {
        return autoreleasepool {
            guard let handle = try? FileHandle(forReadingFrom: url) else { return nil }
            defer { try? handle.close() }
            guard let head = try? handle.read(upToCount: 128 * 1024) else { return nil }
            return (try? parse(head, scope: scope, expectedSession: expectedSession, tailIdentity: nil, includeReports: false))?.displayName
        }
    }
    public static func parse(_ data: Data, scope: String, expectedSession: String? = nil, tailIdentity: String? = nil) throws -> CodexBatch {
        try parse(data, scope: scope, expectedSession: expectedSession, tailIdentity: tailIdentity, includeReports: true)
    }
    private static func parse(_ data: Data, scope: String, expectedSession: String?, tailIdentity: String?, includeReports: Bool) throws -> CodexBatch {
        // An unterminated final record is an append in progress, never a completion.
        let lines = data.split(separator: 10, omittingEmptySubsequences: false).dropLast()
        var identity: AgentIdentity? = tailIdentity.map { AgentIdentity(source: "codex", accountScope: scope, stableAgentID: $0) }
        var starts: [String: Date] = [:]
        var aborted = Set<String>()
        var currentTurn: String?
        var reports: [Report] = []
        var firstUser: String?
        var sawUser = false
        var sessionTitle: String?
        var firstUserTitle: String?
        var project: String?
        let fractional = includeReports ? ISO8601DateFormatter() : nil
        fractional?.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let plain = includeReports ? ISO8601DateFormatter() : nil
        for line in lines where !line.isEmpty {
            // Tool output and reasoning lines are most of a transcript's bytes and never
            // matter here; skip their JSON decode when the record type is visible up front.
            if let kind = recordType(line) {
                if kind != "session_meta", kind != "event_msg",
                   !(kind == "response_item" && (!sawUser || firstUserTitle == nil)) { continue }
                // A title read needs the first usable user message and every
                // identity record, but no later event dates or report bodies.
                if !includeReports, kind == "event_msg", sawUser, firstUserTitle != nil { continue }
            }
            guard let root = try? JSONSerialization.jsonObject(with: Data(line)) as? [String: Any],
                  let type = root["type"] as? String, let payload = root["payload"] as? [String: Any] else { continue }
            if type == "session_meta" {
                guard let session = payload["id"] as? String, !session.isEmpty else { throw CodexSourceFailure.missingIdentity }
                if let expectedSession, session != expectedSession { throw CodexSourceFailure.changedIdentity }
                if let identity, identity.stableAgentID != session { throw CodexSourceFailure.changedIdentity }
                identity = AgentIdentity(source: "codex", accountScope: scope, stableAgentID: session)
                sessionTitle = SessionTitle.userMessage(payload["name"] as? String)
                    ?? SessionTitle.userMessage(payload["title"] as? String)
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
                    firstUserTitle = SessionTitle.userMessage(payload["message"] as? String)
                } else if type == "response_item", payload["role"] as? String == "user" {
                    let content = payload["content"]
                    let text = content as? String ?? (content as? [[String: Any]])?
                        .filter { ["text", "input_text"].contains($0["type"] as? String ?? "") }
                        .compactMap { $0["text"] as? String }.joined(separator: "\n")
                    firstUserTitle = SessionTitle.userMessage(text)
                }
            }
            guard includeReports, type == "event_msg" else { continue }
            let event = payload["type"] as? String
            let turn = payload["turn_id"] as? String
            if event == "turn_aborted", let abortedTurn = turn ?? currentTurn { aborted.insert(abortedTurn) }
            guard event == "task_started" || event == "task_complete" else { continue }
            let dateText = root["timestamp"] as? String ?? ""
            let date = fractional?.date(from: dateText) ?? plain?.date(from: dateText)
            if event == "task_started", let turn, let date { starts[turn] = date; currentTurn = turn }
            guard event == "task_complete" else { continue }
            guard let identity, let turn, !turn.isEmpty, let date, (starts[turn].map { date >= $0 } ?? (tailIdentity != nil)),
                  let text = payload["last_agent_message"] as? String, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { continue }
            if aborted.contains(turn) { continue }
            var report = Report(nativeID: turn, agent: identity, text: text, occurredAt: date, sourceStatus: "来源报告本轮完成")
            report.requirementContext = tailIdentity == nil ? firstUser : nil
            reports.append(report)
        }
        guard let identity else { throw CodexSourceFailure.missingIdentity }
        return CodexBatch(identity: identity, reports: reports.filter { !aborted.contains($0.nativeID) },
            displayName: tailIdentity == nil ? SessionTitle.displayName(title: sessionTitle ?? firstUserTitle, project: project) : nil)
    }
}
