import Foundation

public enum HookFailure: Error { case invalid, unsupported, missingCompletion, conflict }

/// A receipt is optional in old stores; it distinguishes transport from source identity.
public struct HookReceipt: Codable, Equatable, Sendable {
    public var fileNativeID: String?
    public var transport: String
    public init(transport: String = "hook", fileNativeID: String? = nil) { self.transport = transport; self.fileNativeID = fileNativeID }
}

public struct HookCompletion: Sendable {
    public var source: String
    public var session: String
    public var nativeID: String
    public var text: String
    public var context: String?
    public var occurredAt: Date
    public var workspace: String?
}

/// Decodes final results only: a `Stop` with a final message. Lifecycle events without text are
/// acknowledged, never promoted to invented completions. No network requests, no file reads.
public enum HookPayload {
    public static let maximumBytes = 512 * 1024
    /// Claude Code and Codex post the same `Stop` shape (`session_id`, `turn_id`,
    /// `last_assistant_message`, `cwd`); the DeepSeek Harness plugin mirrors it with `completion_id`.
    public static func decode(_ data: Data, agent: String) throws -> HookCompletion? {
        guard data.count <= maximumBytes,
              let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else { throw HookFailure.invalid }
        let source = agent
        guard Platform.named(source) != nil else { throw HookFailure.unsupported }
        let event = object["hook_event_name"] as? String ?? object["event"] as? String ?? ""
        guard event == "Stop" else { return nil }
        guard let session = object["session_id"] as? String, !session.isEmpty, session.utf8.count <= 512 else { throw HookFailure.invalid }
        let text = object["last_assistant_message"] as? String
        var native = object["turn_id"] as? String ?? object["completion_id"] as? String
        if source == ClaudeCodeHook.source, let text { native = ClaudeCodeHook.turnID(object, text: text) }
        let date = date(object["timestamp"])
        let context = object["requirement_context"] as? String ?? object["prompt"] as? String
        guard let text, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        guard text.utf8.count <= 256 * 1024 else { throw HookFailure.invalid }
        guard let native, !native.isEmpty, native.utf8.count <= 1024 else { throw HookFailure.missingCompletion }
        return HookCompletion(source: source, session: session, nativeID: source == "codex" ? native : "hook:" + native,
                              text: text, context: context.map { String($0.prefix(16_384)) },
                              occurredAt: date ?? Date(), workspace: object["cwd"] as? String)
    }
    private static func date(_ value: Any?) -> Date? {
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
        let scope = roots.scope(for: completion.source)
        let matched = store.snapshot.agents.filter { $0.id.source == completion.source && $0.id.stableAgentID == completion.session && $0.id.accountScope.hasPrefix(scope) }
        guard matched.count <= 1 else { throw HookFailure.conflict }
        let identity = matched.first?.id ?? AgentIdentity(source: completion.source, accountScope: scope, stableAgentID: completion.session)
        var report = Report(nativeID: completion.nativeID, agent: identity, text: completion.text, occurredAt: completion.occurredAt, sourceStatus: "Hook 完成回报")
        report.hookReceipt = HookReceipt(); report.requirementContext = completion.context
        if silent { report.automaticEligible = false }
        var batch = ReportBatch(identity: identity, reports: [report])
        batch.workingDirectory = completion.workspace
        return try store.admit(batch)
    }
}
