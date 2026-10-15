import Foundation
import CryptoKit

public enum HookFailure: Error { case invalid, unsupported, missingCompletion, disabled, conflict }

/// A receipt is optional in old stores; it distinguishes transport from source identity.
public struct HookReceipt: Codable, Sendable {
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
    public var transcriptPath: String? = nil
}

/// Decodes final results only. Tool/status/idle-without-text events are acknowledged,
/// never promoted to invented completions. No network requests or source discovery.
public enum HookPayload {
    public static let maximumBytes = 512 * 1024
    public static func decode(_ data: Data, agent: String, home: URL? = nil) throws -> HookCompletion? {
        guard data.count <= maximumBytes,
              let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else { throw HookFailure.invalid }
        let source = agent
        guard ["codex", "cursor", "opencode", "gemini", "zcode", "deepseek-harness"].contains(source) else { throw HookFailure.unsupported }
        let event = object["hook_event_name"] as? String ?? object["event"] as? String ?? ""
        guard ["Stop", "stop", "afterAgentResponse", "task_complete", "session.idle", "AfterAgent"].contains(event) else { return nil }
        guard let session = object["session_id"] as? String ?? object["conversation_id"] as? String,
              !session.isEmpty, session.utf8.count <= 512 else { throw HookFailure.invalid }
        var text = object["last_assistant_message"] as? String ?? object["last_agent_message"] as? String
            ?? object["final_text"] as? String ?? object["prompt_response"] as? String
        if event == "afterAgentResponse" { text = object["text"] as? String ?? text }
        var native = object["turn_id"] as? String ?? object["generation_id"] as? String
            ?? object["completion_id"] as? String ?? object["event_id"] as? String
        if SourcePreferences.optInHooks.contains(source), event != "Stop" { return nil }
        if source == "zcode" { native = object["turnId"] as? String ?? native }
        let date = date(object["timestamp"])
        let context = object["requirement_context"] as? String ?? object["prompt"] as? String
        if source == "gemini", let timestamp = object["timestamp"] as? String, date != nil, let text {
            native = SHA256.hash(data: Data((session + "\u{0}" + timestamp + "\u{0}" + text).utf8)).map { String(format: "%02x", $0) }.joined()
        }
        guard let text, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        guard text.utf8.count <= 256 * 1024 else { throw HookFailure.invalid }
        if source == "cursor", home != nil, !(object["transcript_path"] is String) { throw HookFailure.missingCompletion }
        guard let native, !native.isEmpty, native.utf8.count <= 1024 else { throw HookFailure.missingCompletion }
        return HookCompletion(source: source, session: session, nativeID: source == "codex" ? native : "hook:" + native,
                              text: text, context: context.map { String($0.prefix(16_384)) },
                              occurredAt: date ?? Date(), workspace: object["cwd"] as? String, transcriptPath: object["transcript_path"] as? String)
    }
    private static func date(_ value: Any?) -> Date? {
        guard let value = value as? String else { return nil }
        let formatter = ISO8601DateFormatter(); formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return formatter.date(from: value) ?? ISO8601DateFormatter().date(from: value)
    }
}

@MainActor public enum HookIngest {
    @discardableResult public static func receive(_ completion: HookCompletion, in store: InboxStore, roots: SourceRoots, silent: Bool = false) throws -> Bool {
        if (store.snapshot.sourcePreferences?.hookDisabledSources ?? []).contains(completion.source) { throw HookFailure.disabled }
        if let kind = SourceKind(rawValue: completion.source), !(store.snapshot.sourcePreferences ?? SourcePreferences()).isEnabled(kind) { throw HookFailure.disabled }
        if SourcePreferences.hookSources.contains(completion.source),
           !(store.snapshot.sourcePreferences ?? SourcePreferences()).hookIsEnabled(completion.source) { throw HookFailure.disabled }
        var canonical: Report?
        if completion.source == "cursor", let path = completion.transcriptPath {
            let url = URL(fileURLWithPath: path).standardizedFileURL
            let root = roots.directory(.cursor).standardizedFileURL
            guard url.path.hasPrefix(root.path + "/"), url.resolvingSymlinksInPath() == url else { throw HookFailure.invalid }
            let batch = try CursorSource.read(url: url, scope: roots.scope(.cursor), now: Date().addingTimeInterval(30))
            guard batch.identity.stableAgentID == completion.session, let last = batch.reports.last, last.text == completion.text else { throw HookFailure.conflict }
            canonical = last
        }
        let scope = completion.source == "codex" ? roots.scope(.codex) : completion.source == "cursor" ? roots.scope(.cursor) : roots.localScope + ":" + completion.source
        let matched = store.snapshot.agents.filter { $0.id.source == completion.source && $0.id.stableAgentID == completion.session && $0.id.accountScope.hasPrefix(scope) }
        guard matched.count <= 1 else { throw HookFailure.conflict }
        let identity = canonical?.agent ?? matched.first?.id ?? AgentIdentity(source: completion.source, accountScope: scope, stableAgentID: completion.session)
        if (store.snapshot.sourcePreferences?.disconnectedSessions ?? []).contains(identity) { throw HookFailure.disabled }
        if store.snapshot.agents.allSatisfy({ $0.id != identity }) {
            try store.save(store.newProfile(id: identity, name: PlatformSpeakerNames.name(completion.source), availableVoices: []))
            try store.ensurePlatformSpeakers()
        }
        var report = Report(nativeID: completion.nativeID, agent: identity, text: completion.text, occurredAt: canonical?.occurredAt ?? completion.occurredAt, sourceStatus: "Hook 完成回报")
        report.hookReceipt = HookReceipt(fileNativeID: canonical?.nativeID); report.requirementContext = completion.context
        if silent { report.automaticEligible = false }
        let received = try store.receive(report, historical: false)
        store.flush()
        guard store.persistFailure == nil else { throw HookFailure.invalid }
        return received
    }
}
