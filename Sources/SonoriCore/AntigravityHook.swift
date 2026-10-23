import CryptoKit
import Foundation
import OSLog

/// Antigravity (the desktop App, the IDE and the `agy` CLI share one harness) runs hooks from
/// `~/.gemini/config/hooks.json`; the App runs the turn-end `Stop` from 2.6.0. Its payloads are
/// camelCase and carry no event name, no prompt and no reply text (the harness strips its own
/// `lastUserInput` and `finalModelOutput` before a command hook sees them): every event names
/// `conversationId`, `workspacePaths` and `transcriptPath`, one of the two logs in
/// `brain/<conversationId>/.system_generated/logs/` (App 2.25.0 names `transcript_full.jsonl`, the
/// hook docs `transcript.jsonl`). So the forwarder passes the event in the query, and Sonori reads
/// the tail of the compact log once per event: the last explicit user input is the turn's prompt,
/// the planner records the run ended on are the final reply. `PreInvocation` fires before every
/// model call of a turn; all of them key the same start (the prompt's step), so the store's dedupe
/// keeps one opening.
public enum AntigravityHook {
    public static let source = "antigravity"
    public static let events = ["PreInvocation", "Stop"]
    /// How much of a transcript's tail is read; a turn's final reply lives there.
    static let tailBytes = 1 << 20
    private static let maximumTextBytes = 256 * 1024

    /// Why a payload was turned away, named without its values: real payloads exist only on the
    /// user's Mac, so the status line and the log keep this much to go on.
    public enum Rejection: String, Error {
        case conversationMissing, conversationMalformed, transcriptMissing, transcriptNotAbsolute,
             transcriptOutsideGemini, transcriptOutsideAntigravity, transcriptNotLog, transcriptOtherConversation
        public var explanation: String {
            switch self {
            case .conversationMissing: "载荷顶层没有 conversationId"
            case .conversationMalformed: "conversationId 不是会话编号"
            case .transcriptMissing: "载荷顶层没有 transcriptPath"
            case .transcriptNotAbsolute: "transcriptPath 不是绝对路径"
            case .transcriptOutsideGemini: "transcriptPath 不在 ~/.gemini 下"
            case .transcriptOutsideAntigravity: "transcriptPath 不在 ~/.gemini/antigravity… 下"
            case .transcriptNotLog: "transcriptPath 不是 brain/<会话>/.system_generated/logs/ 下的 transcript.jsonl 或 transcript_full.jsonl"
            case .transcriptOtherConversation: "transcriptPath 属于另一个会话"
            }
        }
    }

    static func decode(_ object: [String: Any], event: String, home: URL) throws -> HookCompletion? {
        guard events.contains(event) else { return nil }
        guard let conversation = object["conversationId"] as? String else { throw Rejection.conversationMissing }
        guard isConversationID(conversation) else { throw Rejection.conversationMalformed }
        guard let transcript = object["transcriptPath"] as? String else { throw Rejection.transcriptMissing }
        let workspace = (object["workspacePaths"] as? [Any])?.first as? String
        let file = try Transcript.validated(transcript, conversation: conversation, home: home)
        if event == "Stop", !endedWithReply(object) { return noReport(event, "runEndedWithoutReply") }
        guard let turn = Transcript.read(file) else { return noReport(event, "noTurnInCompactLog") }
        if event == "PreInvocation" {
            guard let prompt = turn.prompt else { return noReport(event, "noPrompt") }
            var completion = HookCompletion(source: source, session: conversation, nativeID: "start:" + digest(turn.key), text: "",
                                            context: String(prompt.prefix(16_384)), occurredAt: Date(), workspace: workspace)
            completion.phase = .started
            return completion
        }
        guard let text = turn.reply else { return noReport(event, "noReply") }
        guard text.utf8.count <= maximumTextBytes else { return noReport(event, "replyTooLong") }
        return HookCompletion(source: source, session: conversation, nativeID: "hook:" + digest(turn.key + "\u{0}" + text),
                              text: text, context: turn.prompt.map { String($0.prefix(16_384)) }, occurredAt: Date(), workspace: workspace)
    }

    /// An accepted event that leaves no report, logged by reason only: with real transcripts only on
    /// the user's Mac, this tells a run that ended without a reply from a log Sonori could not use.
    private static func noReport(_ event: String, _ reason: String) -> HookCompletion? {
        Logger(subsystem: "Sonori", category: "Hook").notice("Antigravity \(event, privacy: .public) left no report: \(reason, privacy: .public)")
        return nil
    }

    /// Only a run the model itself ended has a final reply; one the user stopped or halted, that
    /// failed, or that a limit cut short ends on narration or half an answer. `terminationReason`
    /// is the executor's reason without its enum prefix (`NO_TOOL_CALL` for a normal end; the hook
    /// docs show lowercase examples), and a reason not known to break a run counts as an end.
    static func endedWithReply(_ object: [String: Any]) -> Bool {
        if let error = object["error"] as? String, !error.isEmpty { return false }
        guard let reason = (object["terminationReason"] as? String)?.uppercased() else { return true }
        return !reason.hasPrefix("MAX_") && !["CANCEL", "HALT", "ERROR"].contains { reason.contains($0) }
    }

    static func isConversationID(_ value: String) -> Bool {
        (1...128).contains(value.utf8.count) && value.utf8.allSatisfy { $0 == UInt8(ascii: "-") || ($0 >= 48 && $0 <= 57) || ($0 >= 65 && $0 <= 90) || ($0 >= 97 && $0 <= 122) }
    }
    private static func digest(_ text: String) -> String {
        SHA256.hash(data: Data(text.utf8)).map { String(format: "%02x", $0) }.joined()
    }

    /// The current turn as the transcript tells it. Each line is one step (`step_index`, `type`,
    /// `source`, `content`, `tool_calls`, `truncated_fields`), as the App's own conversation-log
    /// notes describe them; that is no stable protocol, so anything unexpected reads as "no turn".
    struct Turn: Equatable {
        var prompt: String?
        var reply: String?
        /// The prompt's `step_index`: the same words typed again later are another turn.
        var step: Int?
        /// Names the turn alike in every event of it, however far its tool output has grown.
        var key: String { (step.map { "\($0)\u{0}" } ?? "") + (prompt ?? "") }
    }
    enum Transcript {
        /// Accepts only a log of this conversation under the user's `~/.gemini` (App, IDE or CLI
        /// data directory), after resolving symlinks, and returns the compact one beside it.
        static func validated(_ path: String, conversation: String, home: URL) throws -> URL {
            guard path.hasPrefix("/") else { throw Rejection.transcriptNotAbsolute }
            let gemini = home.appendingPathComponent(".gemini").resolvingSymlinksInPath().standardizedFileURL.pathComponents
            let resolved = URL(fileURLWithPath: path).resolvingSymlinksInPath().standardizedFileURL
            let parts = resolved.pathComponents
            guard parts.count > gemini.count, Array(parts.prefix(gemini.count)) == gemini else { throw Rejection.transcriptOutsideGemini }
            guard parts[gemini.count].hasPrefix("antigravity") else { throw Rejection.transcriptOutsideAntigravity }
            // brain/<conversation>/.system_generated/logs/<log>, below the product directory.
            let tail = Array(parts.dropFirst(gemini.count + 1).suffix(5))
            guard tail.count == 5, tail[0] == "brain", Array(tail[2...3]) == [".system_generated", "logs"],
                  ["transcript.jsonl", "transcript_full.jsonl"].contains(tail[4]) else { throw Rejection.transcriptNotLog }
            guard tail[1] == conversation else { throw Rejection.transcriptOtherConversation }
            return resolved.deletingLastPathComponent().appendingPathComponent("transcript.jsonl")
        }
        /// Reads the compact log, where a long tool output is cut short and a long turn still
        /// fits the tail; a reply step it cut short is taken whole from `transcript_full.jsonl`
        /// beside it (not a symlink).
        static func read(_ file: URL) -> Turn? {
            guard isRegularFile(file), let data = tail(of: file) else { return nil }
            return parse(data, partialFirstLine: data.count == AntigravityHook.tailBytes) { steps in
                let full = file.deletingLastPathComponent().appendingPathComponent("transcript_full.jsonl")
                guard isRegularFile(full), let data = tail(of: full) else { return [:] }
                return contents(of: steps, in: data, partialFirstLine: data.count == AntigravityHook.tailBytes)
            }
        }
        private static func isRegularFile(_ url: URL) -> Bool {
            guard let values = try? url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey]) else { return false }
            return values.isRegularFile == true && values.isSymbolicLink != true
        }
        private static func tail(of url: URL) -> Data? {
            guard let handle = try? FileHandle(forReadingFrom: url) else { return nil }
            defer { try? handle.close() }
            guard let size = try? handle.seekToEnd() else { return nil }
            let offset = size > UInt64(AntigravityHook.tailBytes) ? size - UInt64(AntigravityHook.tailBytes) : 0
            guard (try? handle.seek(toOffset: offset)) != nil else { return nil }
            return try? handle.readToEnd() ?? Data()
        }
        struct Record {
            let type: String
            let source: String
            let content: String?
            let step: Int?
            /// The compact log cut `content` short.
            let truncated: Bool
            /// A planner step that called tools narrates; it is not the run's last word.
            let calledTools: Bool
        }
        /// `partialFirstLine`: the window started mid-file, so its first line is incomplete.
        static func records(in data: Data, partialFirstLine: Bool) -> [Record] {
            var lines = data.split(separator: UInt8(ascii: "\n"), omittingEmptySubsequences: true)
            if partialFirstLine, !lines.isEmpty { lines.removeFirst() }
            return lines.compactMap { line in
                guard let object = try? JSONSerialization.jsonObject(with: line) as? [String: Any], let type = object["type"] as? String else { return nil }
                let cut = object["truncated_fields"] as? [String] ?? []
                let calls = object["tool_calls"]
                return Record(type: type, source: object["source"] as? String ?? "", content: object["content"] as? String,
                              step: object["step_index"] as? Int, truncated: cut.contains("content"),
                              calledTools: cut.contains("tool_calls") || (calls as? [Any])?.isEmpty == false || (calls as? String)?.isEmpty == false)
            }
        }
        /// `whole` returns the untruncated content of the given steps, where it can.
        static func parse(_ data: Data, partialFirstLine: Bool, whole: (Set<Int>) -> [Int: String] = { _ in [:] }) -> Turn? {
            let records = records(in: data, partialFirstLine: partialFirstLine)
            // The turn starts at the last explicit user input; an older window without one is no turn.
            guard let start = records.lastIndex(where: { $0.type == "USER_INPUT" && $0.source == "USER_EXPLICIT" }) else { return nil }
            var turn = Turn(prompt: userText(records[start].content), step: records[start].step)
            // The reply is the run of planner text at the end, after the last tool call; steps the
            // harness logs after it are skipped.
            var reply: [Record] = []
            for record in records[(start + 1)...].reversed() {
                guard record.type == "PLANNER_RESPONSE" else { if reply.isEmpty { continue } else { break } }
                if record.calledTools { break }
                if let content = record.content, !content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { reply.insert(record, at: 0) }
            }
            let cut = Set(reply.filter(\.truncated).compactMap(\.step))
            let full = cut.isEmpty ? [:] : whole(cut)
            let joined = reply.map { record in record.step.flatMap { full[$0] } ?? record.content ?? "" }
                .joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
            if !joined.isEmpty { turn.reply = joined }
            return turn
        }
        /// The content of the given steps; a step logged twice keeps its last line.
        static func contents(of steps: Set<Int>, in data: Data, partialFirstLine: Bool) -> [Int: String] {
            var found: [Int: String] = [:]
            for record in records(in: data, partialFirstLine: partialFirstLine) {
                if let step = record.step, steps.contains(step), let content = record.content { found[step] = content }
            }
            return found
        }
        /// The harness wraps what the user typed in `<USER_REQUEST>` tags.
        private static func userText(_ content: String?) -> String? {
            guard var text = content?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty else { return nil }
            if text.hasPrefix("<USER_REQUEST>"), text.hasSuffix("</USER_REQUEST>") {
                text = String(text.dropFirst("<USER_REQUEST>".count).dropLast("</USER_REQUEST>".count)).trimmingCharacters(in: .whitespacesAndNewlines)
            }
            return text.isEmpty ? nil : text
        }
    }
}
