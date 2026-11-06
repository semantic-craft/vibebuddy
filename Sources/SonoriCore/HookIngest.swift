import Foundation

public enum HookFailure: Error { case invalid, unsupported, missingCompletion, conflict }

/// A receipt is optional in old stores; it distinguishes transport from source identity.
public struct HookReceipt: Codable, Equatable, Sendable {
    public var transport: String
    public init(transport: String = "hook") { self.transport = transport }
}

/// Which end of a turn a hook reported (AgentVibes' two-point protocol): the agent took the
/// prompt, or it finished answering.
public enum TurnPhase: String, Codable, Sendable { case started, finished }

public struct HookCompletion: Sendable {
    public var phase: TurnPhase = .finished
    public var transport: String = "hook"
    public var source: String
    public var session: String
    public var nativeID: String
    public var text: String
    public var context: String?
    public var occurredAt: Date
    public var workspace: String?
    /// The speaker the session belongs to when the platform names it rather than a working
    /// directory: each Grok Bot bot (`GrokBotFeed`).
    public var speaker: ProjectKey?
}

/// Decodes the two ends of a turn: a `UserPromptSubmit` (the agent took the prompt) and a `Stop`
/// with a final message. Other lifecycle events are acknowledged, never promoted to invented
/// completions. No network requests; the only file read is Antigravity's transcript (see
/// `AntigravityHook`), because its hook payload carries no text.
public enum HookPayload {
    public static let maximumBytes = 512 * 1024
    /// Claude Code and Codex post the same `Stop` shape (`session_id`, `turn_id`,
    /// `last_assistant_message`, `cwd`) and the same `UserPromptSubmit` shape (`session_id`,
    /// `turn_id`, `prompt`, `cwd`; Claude Code derives its turn identity from the payload).
    /// The DSH file watcher uses this internal envelope with `completion_id`; its HTTP
    /// plugin endpoint remains rejected by the App before decoding.
    public static func decode(_ data: Data, agent: String, event: String = "", home: URL? = nil) throws -> HookCompletion? {
        guard data.count <= maximumBytes,
              let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else { throw HookFailure.invalid }
        // Grok imports Claude's hooks too: retain Grok identity and opt-in even when a
        // payload reaches us through that compatibility command. Native + imported delivery
        // then share one receipt identity rather than creating two platform speakers.
        let source = (agent == ClaudeCodeHook.source && GrokBuildHook.isNativePayload(object)) ? GrokBuildHook.source : agent
        guard Platform.named(source) != nil else { throw HookFailure.unsupported }
        if source == CindyHook.source { return try CindyHook.decode(data) }
        if source == GrokBuildHook.source { return try GrokBuildHook.decode(object) }
        if source == ZCodeHook.source { return try ZCodeHook.decode(object) }
        if source == AntigravityHook.source {
            guard let home else { throw HookFailure.invalid }
            return try AntigravityHook.decode(object, event: event, home: home)
        }
        guard source == "codex" || source == ClaudeCodeHook.source || source == "deepseek-harness" else { throw HookFailure.unsupported }
        let event = object["hook_event_name"] as? String ?? object["event"] as? String ?? ""
        guard event == "Stop" || event == "UserPromptSubmit" else { return nil }
        guard let session = object["session_id"] as? String, !session.isEmpty, session.utf8.count <= 512 else { throw HookFailure.invalid }
        let date = date(object["timestamp"])
        if event == "UserPromptSubmit" { return try start(object, source: source, session: session, date: date) }
        let text = object["last_assistant_message"] as? String
        var native = object["turn_id"] as? String ?? object["completion_id"] as? String
        if source == ClaudeCodeHook.source, let text { native = ClaudeCodeHook.turnID(object, text: text) }
        let context = object["requirement_context"] as? String ?? object["prompt"] as? String
        guard let text, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        guard text.utf8.count <= 256 * 1024 else { throw HookFailure.invalid }
        guard let native, !native.isEmpty, native.utf8.count <= 1024 else { throw HookFailure.missingCompletion }
        return HookCompletion(source: source, session: session, nativeID: source == "codex" ? native : "hook:" + native,
                              text: text, context: context.map { String($0.prefix(16_384)) },
                              occurredAt: date ?? Date(), workspace: object["cwd"] as? String)
    }
    /// The start of a turn carries no assistant text; its spoken line is Sonori's own (see
    /// `TurnOpening`). The prompt is kept as context only. Claude Code sends no turn ID, so the
    /// turn is keyed by its prompt within the session, like its `Stop` is keyed by its text.
    private static func start(_ object: [String: Any], source: String, session: String, date: Date?) throws -> HookCompletion? {
        let prompt = (object["prompt"] as? String).flatMap { $0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : $0 }
        guard prompt?.utf8.count ?? 0 <= 256 * 1024 else { throw HookFailure.invalid }
        var native = object["turn_id"] as? String ?? object["completion_id"] as? String
        if source == ClaudeCodeHook.source { native = ClaudeCodeHook.turnID(object, text: prompt ?? "") }
        guard let native, !native.isEmpty, native.utf8.count <= 1024 else { throw HookFailure.missingCompletion }
        var completion = HookCompletion(source: source, session: session, nativeID: "start:" + native, text: "",
                                        context: prompt.map { String($0.prefix(16_384)) }, occurredAt: date ?? Date(), workspace: object["cwd"] as? String)
        completion.phase = .started
        return completion
    }
    static func date(_ value: Any?) -> Date? {
        guard let value = value as? String else { return nil }
        let formatter = ISO8601DateFormatter(); formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return formatter.date(from: value) ?? ISO8601DateFormatter().date(from: value)
    }
}

@MainActor public enum HookIngest {
    /// The listener's path: the receipt is acknowledged once the state file is current, and the
    /// main thread keeps running while the writer commits.
    @discardableResult public static func receive(_ completion: HookCompletion, in store: InboxStore, roots: SourceRoots, silent: Bool = false) async throws -> IntakeOutcome {
        let outcome = try accept(completion, in: store, roots: roots, silent: silent)
        guard await store.commitDurably() == nil else { throw HookFailure.invalid }
        return outcome
    }
    /// Synchronous variant that waits for the commit on the calling thread (tests, CLI checks).
    @discardableResult public static func receive(_ completion: HookCompletion, in store: InboxStore, roots: SourceRoots, silent: Bool = false) throws -> IntakeOutcome {
        let outcome = try accept(completion, in: store, roots: roots, silent: silent)
        store.flush()
        guard store.persistFailure == nil else { throw HookFailure.invalid }
        return outcome
    }
    /// Resolves the hook's session, then hands the report to intake. Persistence is the caller's.
    private static func accept(_ completion: HookCompletion, in store: InboxStore, roots: SourceRoots, silent: Bool) throws -> IntakeOutcome {
        let preferences = store.snapshot.sourcePreferences ?? SourcePreferences()
        guard preferences.isEnabled(platform: completion.source) else { return .disabled }
        if completion.phase == .started, !preferences.announcesTurnStart { return .ignored }
        if completion.phase == .finished, !preferences.announcesTurnFinish { return .ignored }
        let scope = roots.scope(for: completion.source)
        let matched = store.snapshot.agents.filter { $0.id.source == completion.source && $0.id.stableAgentID == completion.session && $0.id.accountScope.hasPrefix(scope) }
        guard matched.count <= 1 else { throw HookFailure.conflict }
        let identity = matched.first?.id ?? AgentIdentity(source: completion.source, accountScope: scope, stableAgentID: completion.session)
        let started = completion.phase == .started
        var report = Report(nativeID: completion.nativeID, agent: identity, text: started ? TurnOpening.line(nil, .chinese, seed: completion.nativeID) : completion.text,
                            occurredAt: completion.occurredAt, sourceStatus: completion.transport == "file" ? "只读会话完成回报" : started ? "Hook 开始回报" : "Hook 完成回报")
        report.hookReceipt = HookReceipt(transport: completion.transport); report.requirementContext = completion.context
        if started { report.phase = .started }
        if silent { report.automaticEligible = false }
        var batch = ReportBatch(identity: identity, reports: [report])
        batch.workingDirectory = completion.workspace
        batch.speaker = completion.speaker
        return try store.admit(batch)
    }
}
