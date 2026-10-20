import Foundation

/// How a batch of reports reached Sonori. Callers state facts they own; intake applies the rules.
public enum IntakeOrigin: Equatable, Sendable {
    /// Pushed by an agent's hook. Always live.
    case hook
    /// A session file connected now. `automatic` when discovery attached it without the user.
    /// A first attachment takes the file's backlog as history. `revived` re-attaches a file read
    /// before: its unexpired, unseen reports are live.
    case attach(automatic: Bool, revived: Bool)
    /// A connected session file read again. `baselined` when it was read before with no pause since.
    case poll(baselined: Bool)
}

public enum IntakeOutcome: Equatable, Sendable {
    case received(Int)
    /// Nothing new: exact retries, aliases, or only expired history.
    case duplicate
    /// The platform is switched off; nothing was stored.
    case disabled
    public var count: Int { if case .received(let count) = self { count } else { 0 } }
}

@MainActor extension InboxStore {
    /// Report intake: the one place that decides whether a batch is taken, which session it
    /// belongs to, and which reports are live. Applies to memory; persistence is the caller's.
    /// Throws only for conflicting evidence or invalid state.
    @discardableResult
    public func admit(_ batch: CodexBatch, origin: IntakeOrigin, now: Date = .now) throws -> IntakeOutcome {
        let identity = batch.identity
        guard (snapshot.sourcePreferences ?? SourcePreferences()).isEnabled(platform: identity.source) else { return .disabled }
        let known = snapshot.agents.contains { $0.id == identity }
        var incoming = batch.reports
        switch origin {
        case .attach(_, revived: true):
            let reference = max(now, batch.reports.map(\.orderingDate).max() ?? now)
            incoming = incoming.filter { $0.orderingDate >= reference.addingTimeInterval(-LiveRetention.maxAge) }
        case .poll where !known:
            // A retained connection must not resurrect a removed session for duplicate or expired history.
            let cutoff = now.addingTimeInterval(-LiveRetention.maxAge)
            incoming = incoming.filter { seenReportIDs.contains($0.id) || $0.orderingDate >= cutoff }
            guard incoming.contains(where: { !seenReportIDs.contains($0.id) }) else { return .duplicate }
        default:
            break
        }
        if !known {
            var profile = newProfile(id: identity, name: batch.displayName ?? sessionName(identity), availableVoices: availableVoices?() ?? [])
            profile.joinedAt = now
            profile.isNewSession = origin.isAutomatic
            if let department = batch.department, !department.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { profile.department = department }
            try save(profile)
            // Kept from the hook path: its platform speaker exists at once. File platforms still get
            // theirs from the launch migration; making that immediate is a separate lineup change.
            if origin == .hook { try ensurePlatformSpeakers() }
        }
        try assignProject(workingDirectory: batch.workingDirectory, to: identity)
        let count = try receive(incoming) { Self.isHistorical($0, origin: origin, now: now, launchedAt: launchedAt) }
        return count > 0 ? .received(count) : .duplicate
    }

    /// The name a removed session had, else the platform name with a short session suffix.
    private func sessionName(_ identity: AgentIdentity) -> String {
        snapshot.reports.last(where: { $0.agent == identity && $0.speakerName != nil })?.speakerName
            ?? "\(Platform.name(of: identity.source)) · \(identity.stableAgentID.suffix(6))"
    }

    static func isHistorical(_ report: Report, origin: IntakeOrigin, now: Date, launchedAt: Date = .distantPast) -> Bool {
        switch origin {
        case .hook: return false
        case .attach(_, let revived): return !revived
        case .poll(let baselined):
            // Long-lived bots replay their backlog; a report already 30 s old is not news.
            guard baselined else { return true }
            // Nothing is kept across launches, so a tail read again after a change still carries
            // turns from before this launch: they happened while Sonori was not listening.
            if report.orderingDate < launchedAt { return true }
            guard let platform = Platform.named(report.agent.source), !platform.isShortLived else { return false }
            return now.timeIntervalSince(report.occurredAt) > 30
        }
    }
}

extension IntakeOrigin {
    var isAutomatic: Bool {
        if case .attach(let automatic, _) = self { return automatic }
        return true
    }
}
