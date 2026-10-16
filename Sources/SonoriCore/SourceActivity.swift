import Foundation

/// Polling tier of one file-source connection, chosen from its last fingerprint change (#140).
public enum SourceActivityTier: Int, Comparable, Sendable, CaseIterable {
    /// Changed within 2 minutes: checked every round (the loop runs at most 3 s apart).
    case active
    /// 2–30 minutes quiet: every 15 s.
    case warm
    /// 30 minutes – 24 hours quiet: every 60 s.
    case idle
    /// More than 24 hours quiet: removed from polling until discovery sees its file change.
    case dormant

    /// Seconds between fingerprint checks; nil while dormant.
    public var interval: TimeInterval? {
        switch self {
        case .active: 3
        case .warm: 15
        case .idle: 60
        case .dormant: nil
        }
    }
    public static func < (lhs: Self, rhs: Self) -> Bool { lhs.rawValue < rhs.rawValue }
}

public struct SourceActivitySchedule: Equatable, Sendable {
    public let tier: SourceActivityTier
    /// The next fingerprint check; nil while dormant (only discovery brings it back).
    public let nextCheck: Date?
    public init(tier: SourceActivityTier, nextCheck: Date?) { self.tier = tier; self.nextCheck = nextCheck }
}

/// Pure mapping from "last change, now" to tier and next check. No clocks, files or state.
public enum SourceActivityPolicy {
    public static let activeWindow: TimeInterval = 2 * 60
    public static let warmWindow: TimeInterval = 30 * 60
    public static let idleWindow: TimeInterval = 24 * 60 * 60

    /// Boundaries: [0, 2 min) active, [2, 30 min) warm, [30 min, 24 h] idle, beyond 24 h dormant.
    /// A change stamped after `now` (clock adjustment) counts as active.
    public static func schedule(lastChange: Date, now: Date) -> SourceActivitySchedule {
        let quiet = now.timeIntervalSince(lastChange)
        let tier: SourceActivityTier
        if quiet < activeWindow { tier = .active }
        else if quiet < warmWindow { tier = .warm }
        else if quiet <= idleWindow { tier = .idle }
        else { tier = .dormant }
        return SourceActivitySchedule(tier: tier, nextCheck: tier.interval.map { now.addingTimeInterval($0) })
    }
}
