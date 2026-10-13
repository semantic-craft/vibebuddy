import Foundation

public enum EvidenceState: String, Codable, Sendable { case observed, mismatch, unknown, disabled }
public struct StatusFact: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var section: String
    public var title: String
    public var state: EvidenceState
    public var actual: String
    public var expected: String
    public var fixHint: String
    public var evidence: String
    public init(_ id: String, _ section: String, _ title: String, _ state: EvidenceState, _ actual: String, _ expected: String, _ fixHint: String, _ evidence: String) {
        self.id = id; self.section = section; self.title = title; self.state = state
        self.actual = actual; self.expected = expected; self.fixHint = fixHint; self.evidence = evidence
    }
}
public struct StatusRecord: Codable, Sendable {
    public var fact: StatusFact
    public var seen: Int
    public var firstSeen: Date
    public var lastSeen: Date
}
public struct StatusSnapshot: Codable, Sendable {
    public var version = 1
    public var changedAt: Date
    public var items: [StatusFact]
    public var records: [StatusRecord]
}
/// Only projected, non-secret status facts enter this store. No raw configs or messages.
@MainActor public final class StatusJournal {
    public private(set) var snapshot = StatusSnapshot(changedAt: .distantPast, items: [], records: [])
    private let url: URL
    public init(url: URL) { self.url = url }
    @discardableResult public func record(_ facts: [StatusFact], now: Date) throws -> Bool {
        guard facts != snapshot.items else { return false }
        var next = snapshot
        for fact in facts where !snapshot.items.contains(fact) {
            if let i = next.records.firstIndex(where: { $0.fact == fact }) {
                next.records[i].seen = min(next.records[i].seen + 1, 1_000_000); next.records[i].lastSeen = now
                let record = next.records.remove(at: i); next.records.append(record)
            } else { next.records.append(StatusRecord(fact: fact, seen: 1, firstSeen: now, lastSeen: now)) }
        }
        next.records = Array(next.records.suffix(64)); next.items = Array(facts.prefix(32)); next.changedAt = now
        let data = try JSONEncoder().encode(next)
        guard data.count <= 128 * 1024 else { throw CocoaError(.fileWriteOutOfSpace) }
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try data.write(to: url, options: .atomic)
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
        snapshot = next; return true
    }
    public var markdown: String {
        var lines = ["# Sonori 状态台账", "", "仅本次进程实际记录的状态进入次数；重复采样不增加 Seen。未知不等于不一致。", ""]
        for r in snapshot.records {
            lines += ["## \(r.fact.title) — Seen \(r.seen)×", "", "- 规则：\(r.fact.expected)", "- 原因／实际：\(r.fact.actual)", "- 证据：\(r.fact.evidence)", "- 建议：\(r.fact.fixHint)", ""]
        }
        return lines.joined(separator: "\n")
    }
}

public struct StatusChangeGate: Sendable {
    private var accepted: [StatusFact]?
    private var pending: [StatusFact]?
    private var pendingSince: Date?
    private var lastSound: Date?
    public init() {}
    /// Debounce changes for 5 seconds. Initial observation is silent; sound at most once/minute.
    public mutating func sample(_ facts: [StatusFact], now: Date) -> (commit: Bool, sound: Bool) {
        guard let accepted else { self.accepted = facts; return (true, false) }
        guard accepted != facts else { pending = nil; pendingSince = nil; return (false, false) }
        guard pending == facts else { pending = facts; pendingSince = now; return (false, false) }
        guard let since = pendingSince, now.timeIntervalSince(since) >= 5 else { return (false, false) }
        self.accepted = facts; pending = nil; pendingSince = nil
        let sound = lastSound.map { now.timeIntervalSince($0) >= 60 } ?? true
        if sound { lastSound = now }
        return (true, sound)
    }
}

@MainActor public final class ActivityAwakeController {
    private let acquire: () -> UInt32?
    private let release: (UInt32) -> Bool
    public private(set) var ownedID: UInt32?
    public private(set) var releaseAt: Date?
    public private(set) var failed = false
    private var retryAt: Date?
    public init(acquire: @escaping () -> UInt32?, release: @escaping (UInt32) -> Bool) { self.acquire = acquire; self.release = release }
    public func update(enabled: Bool, active: Bool, now: Date) {
        guard enabled else { stop(); return }
        if active {
            releaseAt = nil
            if ownedID == nil, retryAt.map({ now >= $0 }) ?? true {
                ownedID = acquire(); failed = ownedID == nil; retryAt = failed ? now.addingTimeInterval(60) : nil
            }
        } else if ownedID != nil {
            if releaseAt == nil { releaseAt = now.addingTimeInterval(120) }
            if let releaseAt, now >= releaseAt { stop() }
        }
    }
    public func stop() {
        if let id = ownedID, !release(id) { failed = true; return }
        ownedID = nil; releaseAt = nil; failed = false; retryAt = nil
    }
}
