import Foundation

/// Stored with Sonori's inbox; a historical import never completes first-report verification.
public struct OnboardingProgress: Codable, Equatable, Sendable {
    public var deferred = false
    public var completed = false
    public var agent: AgentIdentity?
    public var baselineReportIDs: Set<String> = []
    public init() {}
    public func firstNewReport(in reports: [Report]) -> Report? {
        guard let agent else { return nil }
        return reports.first { $0.agent == agent && $0.isLiveReceipt == true && !baselineReportIDs.contains($0.id) }
    }
}

extension InboxSnapshot {
    public var shouldOfferOnboarding: Bool {
        if let onboarding { return !onboarding.deferred && !onboarding.completed }
        return connections.isEmpty && agents.isEmpty
    }
}
