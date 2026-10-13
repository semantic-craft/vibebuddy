import Foundation

/// OSLog owns disk rotation. Bound repeated source diagnostics as well: one error
/// per category per minute, at most 32 remembered categories. UI errors are not suppressed.
struct SourceLogLimiter {
    private var last: [String: Date] = [:]
    mutating func shouldLog(_ category: String, now: Date) -> Bool {
        if let previous = last[category], now.timeIntervalSince(previous) < 60 { return false }
        last = last.filter { now.timeIntervalSince($0.value) < 60 }
        guard last.count < 32 else { return false }
        last[category] = now; return true
    }
}
