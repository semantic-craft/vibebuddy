import CryptoKit
import Foundation

/// ZCode (zai-org/ZCode, CLI and desktop app) reports through user-level hooks in
/// `~/.zcode/cli/config.json` (`hooks.events`, gated by `hooks.enabled`). The Stop payload
/// carries the whole final reply (`responseText`, else the truncated `responsePreview`) plus a
/// stable `turnId`; `stop_hook_active` marks a stop gate that another hook asked to continue,
/// which is not a final answer. Subagents (`Agent` tool) and workflow children set an
/// `agentName` (`zcode-<type>`, `zcode-workflow`, `zcode-expert`); a main session omits it, so
/// only turns without one are user turns.
public enum ZCodeHook {
    public static let source = "zcode"

    /// The documented default main-session identity; never a child marker.
    private static let mainAgentName = "zcode-agent"

    static func decode(_ object: [String: Any]) throws -> HookCompletion? {
        let event = object["hook_event_name"] as? String ?? object["hookEventName"] as? String ?? ""
        let started = event == "UserPromptSubmit"
        guard started || event == "Stop" else { return nil }
        if let agent = object["agentName"] as? String, !agent.isEmpty, agent != mainAgentName { return nil }
        if !started, (object["stop_hook_active"] as? Bool ?? object["stopHookActive"] as? Bool) == true { return nil }
        guard let session = object["session_id"] as? String ?? object["sessionId"] as? String,
              !session.isEmpty, session.utf8.count <= 512 else { throw HookFailure.invalid }
        let text = started ? "" : (object["last_assistant_message"] as? String
            ?? object["responseText"] as? String
            ?? object["responsePreview"] as? String ?? "")
        guard started || !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        let prompt = object["prompt"] as? String
        guard text.utf8.count <= 256 * 1024, (prompt?.utf8.count ?? 0) <= 256 * 1024 else { throw HookFailure.invalid }
        guard let turn = object["turn_id"] as? String ?? object["turnId"] as? String,
              !turn.isEmpty, turn.utf8.count <= 1024 else { throw HookFailure.missingCompletion }
        var completion = HookCompletion(source: source, session: session, nativeID: (started ? "start:" : "hook:") + turn,
                                        text: text, context: prompt.map { String($0.prefix(16_384)) },
                                        occurredAt: HookPayload.date(object["timestamp"]) ?? Date(),
                                        workspace: object["cwd"] as? String)
        completion.phase = started ? .started : .finished
        return completion
    }
}

/// Native Grok Build hooks: https://docs.x.ai/build/features/hooks and upstream event.rs.
/// The native camelCase envelope is authoritative; snake_case fields are additive aliases.
/// No transcript or credential is read. A stop gate may run again after another hook asks Grok
/// to continue, so changed replies in the same prompt have distinct receipt identities.
public enum GrokBuildHook {
    public static let source = "grok-build"

    static func isNativePayload(_ object: [String: Any]) -> Bool {
        object["hookEventName"] is String && object["sessionId"] is String && object["workspaceRoot"] is String
    }

    static func decode(_ object: [String: Any]) throws -> HookCompletion? {
        let event = object["hookEventName"] as? String ?? object["hook_event_name"] as? String ?? ""
        let started = event == "user_prompt_submit" || event == "UserPromptSubmit"
        guard started || event == "stop" || event == "Stop" else { return nil }
        guard object["subagentType"] == nil && object["subagentId"] == nil else { return nil }
        if !started, let reason = object["reason"] as? String, reason != "end_turn" { return nil }
        guard let session = object["sessionId"] as? String ?? object["session_id"] as? String,
              !session.isEmpty, session.utf8.count <= 512 else { throw HookFailure.invalid }
        let text = started ? "" : object["lastAssistantMessage"] as? String ?? object["last_assistant_message"] as? String ?? ""
        guard started || !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        let prompt = object["prompt"] as? String
        guard text.utf8.count <= 256 * 1024, (prompt?.utf8.count ?? 0) <= 256 * 1024 else { throw HookFailure.invalid }
        let timestamp = object["timestamp"] as? String
        let date = HookPayload.date(timestamp)
        let promptID = object["promptId"] as? String ?? object["prompt_id"] as? String
        // Older versions have no promptId; the event timestamp still distinguishes identical
        // replies in later turns while collapsing multiple hook commands for one event.
        guard let turn = promptID ?? (date == nil ? nil : timestamp), !turn.isEmpty, turn.utf8.count <= 1024 else {
            throw HookFailure.missingCompletion
        }
        let digest = SHA256.hash(data: Data((turn + "\u{0}" + text).utf8)).map { String(format: "%02x", $0) }.joined()
        var completion = HookCompletion(source: source, session: session, nativeID: (started ? "start:" : "hook:") + digest,
                                        text: text, context: prompt.map { String($0.prefix(16_384)) }, occurredAt: date ?? Date(),
                                        workspace: object["cwd"] as? String ?? object["workspaceRoot"] as? String)
        completion.phase = started ? .started : .finished
        return completion
    }
}
