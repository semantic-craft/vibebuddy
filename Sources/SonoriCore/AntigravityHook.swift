import CryptoKit
import Foundation

/// Antigravity (the desktop App, the IDE and the `agy` CLI share one harness) runs hooks from
/// `~/.gemini/config/hooks.json`. Its payloads are camelCase and carry no event name, no prompt
/// and no reply text: every event names `conversationId`, `workspacePaths` and `transcriptPath`
/// (`brain/<conversationId>/.system_generated/logs/transcript.jsonl`). So the forwarder passes
/// the event in the query, and Sonori reads the tail of that transcript once per event: the last
/// explicit user input is the turn's prompt, the trailing run of `PLANNER_RESPONSE` records
/// after it is the final reply. `PreInvocation` fires before every model call of a turn; all
/// of them key the same start (the prompt), so the store's dedupe keeps one opening.
public enum AntigravityHook {
    public static let source = "antigravity"
    public static let events = ["PreInvocation", "Stop"]
    /// How much of the transcript's tail is read; a turn's final reply lives there.
    static let tailBytes = 1 << 20
    private static let maximumTextBytes = 256 * 1024

    static func decode(_ object: [String: Any], event: String, home: URL) throws -> HookCompletion? {
        guard events.contains(event) else { return nil }
        guard let conversation = object["conversationId"] as? String, isConversationID(conversation),
              let transcript = object["transcriptPath"] as? String else { throw HookFailure.invalid }
        let workspace = (object["workspacePaths"] as? [Any])?.first as? String
        guard let turn = try Transcript.read(validating: transcript, conversation: conversation, home: home) else { return nil }
        if event == "PreInvocation" {
            guard let prompt = turn.prompt else { return nil }
            var completion = HookCompletion(source: source, session: conversation, nativeID: "start:" + digest(prompt), text: "",
                                            context: String(prompt.prefix(16_384)), occurredAt: Date(), workspace: workspace)
            completion.phase = .started
            return completion
        }
        // A run the harness ended with an error has no final reply; its last narration is not one.
        if let error = object["error"] as? String, !error.isEmpty { return nil }
        guard let text = turn.reply, text.utf8.count <= maximumTextBytes else { return nil }
        return HookCompletion(source: source, session: conversation, nativeID: "hook:" + digest((turn.prompt ?? "") + "\u{0}" + text),
                              text: text, context: turn.prompt.map { String($0.prefix(16_384)) }, occurredAt: Date(), workspace: workspace)
    }

    static func isConversationID(_ value: String) -> Bool {
        (1...128).contains(value.utf8.count) && value.utf8.allSatisfy { $0 == UInt8(ascii: "-") || ($0 >= 48 && $0 <= 57) || ($0 >= 65 && $0 <= 90) || ($0 >= 97 && $0 <= 122) }
    }
    private static func digest(_ text: String) -> String {
        SHA256.hash(data: Data(text.utf8)).map { String(format: "%02x", $0) }.joined()
    }

    /// The current turn as the transcript tells it. Records are `{type, source, content}` lines;
    /// the format is not documented by Google, so anything unexpected reads as "no turn".
    struct Turn: Equatable {
        var prompt: String?
        var reply: String?
    }
    enum Transcript {
        /// Accepts only the canonical transcript of this conversation under the user's `~/.gemini`
        /// (App, IDE or CLI data directory), after resolving symlinks; prefers the untruncated
        /// `transcript_full.jsonl` beside it.
        static func read(validating path: String, conversation: String, home: URL) throws -> Turn? {
            let gemini = home.appendingPathComponent(".gemini").resolvingSymlinksInPath().standardizedFileURL
            let resolved = URL(fileURLWithPath: path).resolvingSymlinksInPath().standardizedFileURL
            let expectedTail = ["brain", conversation, ".system_generated", "logs", "transcript.jsonl"]
            let parts = resolved.pathComponents
            guard parts.count >= gemini.pathComponents.count + expectedTail.count + 1,
                  Array(parts.prefix(gemini.pathComponents.count)) == gemini.pathComponents,
                  Array(parts.suffix(expectedTail.count)) == expectedTail,
                  parts[gemini.pathComponents.count].hasPrefix("antigravity") else { throw HookFailure.invalid }
            var file = resolved
            let full = resolved.deletingLastPathComponent().appendingPathComponent("transcript_full.jsonl")
            if isRegularFile(full) { file = full }
            guard isRegularFile(file), let data = tail(of: file) else { return nil }
            return parse(data, partialFirstLine: data.count == AntigravityHook.tailBytes)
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
        /// `partialFirstLine`: the window started mid-file, so its first line is incomplete.
        static func parse(_ data: Data, partialFirstLine: Bool) -> Turn? {
            var lines = data.split(separator: UInt8(ascii: "\n"), omittingEmptySubsequences: true)
            if partialFirstLine, !lines.isEmpty { lines.removeFirst() }
            struct Record { let type: String; let source: String; let content: String? }
            let records: [Record] = lines.compactMap { line in
                guard let object = try? JSONSerialization.jsonObject(with: line) as? [String: Any], let type = object["type"] as? String else { return nil }
                return Record(type: type, source: object["source"] as? String ?? "", content: object["content"] as? String)
            }
            guard !records.isEmpty else { return nil }
            // The turn starts at the last explicit user input; an older window without one is no turn.
            guard let start = records.lastIndex(where: { $0.type == "USER_INPUT" && $0.source == "USER_EXPLICIT" }) else { return nil }
            var turn = Turn(prompt: userText(records[start].content))
            var reply: [String] = []
            for record in records[(start + 1)...].reversed() {
                guard record.type == "PLANNER_RESPONSE" else { if reply.isEmpty { continue } else { break } }
                if let content = record.content, !content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { reply.insert(content, at: 0) }
            }
            let joined = reply.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
            if !joined.isEmpty { turn.reply = joined }
            return turn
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
