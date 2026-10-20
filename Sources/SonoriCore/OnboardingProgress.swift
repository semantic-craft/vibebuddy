import Foundation

/// Stored with Sonori's inbox; a historical import never completes first-report verification.
public struct OnboardingProgress: Codable, Equatable, Sendable {
    public var deferred = false
    public var completed = false
    public var agent: AgentIdentity?
    /// A platform can be configured before its first project or session arrives.
    public var source: String?
    public var baselineReportIDs: Set<String> = []
    public init() {}
    public func firstNewReport(in reports: [Report], speaker: (AgentIdentity) -> AgentIdentity = { $0 }) -> Report? {
        guard agent != nil || source != nil else { return nil }
        return reports.first { report in
            (agent.map { selected in report.agent == selected || speaker(report.agent) == selected } ?? (report.agent.source == source))
                && report.phase != .started && report.isLiveReceipt == true && !baselineReportIDs.contains(report.id)
        }
    }
}

extension InboxSnapshot {
    public var shouldOfferOnboarding: Bool {
        if let onboarding { return !onboarding.deferred && !onboarding.completed }
        return agents.isEmpty
    }
}
