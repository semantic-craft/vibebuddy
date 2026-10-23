import Foundation

/// One finished turn as a hook delivered it, with what the hook knew about the session.
public struct ReportBatch: Sendable {
    public let identity: AgentIdentity
    public let reports: [Report]
    public let department: String?
    public let displayName: String?
    /// The session's working directory (`cwd` in the hook payload).
    public var workingDirectory: String?
    /// The speaker named by the platform itself (a Grok Bot bot); wins over `workingDirectory`.
    public var speaker: ProjectKey?
    public init(identity: AgentIdentity, reports: [Report], displayName: String? = nil, department: String? = nil) {
        self.identity = identity; self.reports = reports; self.displayName = displayName; self.department = department
    }
}

public enum IntakeOutcome: Equatable, Sendable {
    case received(Int)
    /// Nothing new: an exact retry, or an alias of a report already taken.
    case duplicate
    /// The platform is switched off; nothing was stored.
    case disabled
    /// This kind of event is switched off (turn starts with 「任务开始时也播报」 off); nothing was stored.
    case ignored
    public var count: Int { if case .received(let count) = self { count } else { 0 } }
    /// The outcome's name in the system log.
    public var logName: String {
        switch self { case .received: "received"; case .duplicate: "duplicate"; case .disabled: "disabled"; case .ignored: "ignored" }
    }
}

@MainActor extension InboxStore {
    /// Report intake: the one place that decides whether a batch is taken and which session it
    /// belongs to. A hook fires as the turn ends, so every report it carries is live progress.
    /// Applies to memory; persistence is the caller's. Throws only for conflicting evidence.
    @discardableResult
    public func admit(_ batch: ReportBatch, now: Date = .now) throws -> IntakeOutcome {
        let identity = batch.identity
        guard (snapshot.sourcePreferences ?? SourcePreferences()).isEnabled(platform: identity.source) else { return .disabled }
        if !snapshot.agents.contains(where: { $0.id == identity }) {
            var profile = newProfile(id: identity, name: batch.displayName ?? sessionName(identity), availableVoices: availableVoices?() ?? [])
            profile.joinedAt = now
            profile.isNewSession = true
            if let department = batch.department, !department.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { profile.department = department }
            try save(profile)
            try ensurePlatformSpeakers()
        }
        try assignProject(batch.speaker ?? batch.workingDirectory.flatMap(ProjectKey.resolve), to: identity)
        let count = try receive(batch.reports) { _ in false }
        return count > 0 ? .received(count) : .duplicate
    }

    /// The name a removed session had, else the platform name with a short session suffix.
    private func sessionName(_ identity: AgentIdentity) -> String {
        snapshot.reports.last(where: { $0.agent == identity && $0.speakerName != nil })?.speakerName
            ?? "\(Platform.name(of: identity.source)) · \(identity.stableAgentID.suffix(6))"
    }
}
