import Foundation

/// One quota reading collected on the Mac. `remainingPct == nil` means unknown, never 0.
public struct QuotaReading: Codable, Equatable, Sendable {
    public var provider: String
    public var account: String
    public var remainingPct: Double?
    public var resetsAt: Date?
    public var readAt: Date
    public init(provider: String, account: String, remainingPct: Double?, resetsAt: Date? = nil, readAt: Date) {
        self.provider = provider; self.account = account; self.remainingPct = remainingPct
        self.resetsAt = resetsAt; self.readAt = readAt
    }
    public var key: String { "\(provider)|\(account)" }
}

/// Speaks once when a provider drops below the threshold; re-arms only after it is back at or above it.
public struct QuotaAlertTracker: Codable, Equatable, Sendable {
    public static let threshold: Double = 10
    public private(set) var alerted: Set<String> = []
    private var windows: [String: Date]? = [:]
    public init() {}

    /// Returns readings to announce now. Unknown readings neither alert nor re-arm.
    /// Disabled: nothing is announced or marked (a later enable can still alert once).
    public mutating func evaluate(_ readings: [QuotaReading], enabled: Bool) -> [QuotaReading] {
        var announce: [QuotaReading] = []
        for r in readings {
            guard let pct = r.remainingPct, pct.isFinite, (0...100).contains(pct) else { continue }
            if r.provider == "zcode", let reset = r.resetsAt {
                if let previous = windows?[r.key], reset > previous { alerted.remove(r.key) }
                if windows == nil { windows = [:] }
                if reset >= (windows?[r.key] ?? .distantPast) { windows?[r.key] = reset }
            }
            if pct >= Self.threshold { alerted.remove(r.key); continue }
            guard enabled, !alerted.contains(r.key) else { continue }
            alerted.insert(r.key); announce.append(r)
        }
        return announce
    }

    public mutating func reset(provider: String) {
        windows = windows?.filter { !$0.key.hasPrefix(provider + "|") }
        alerted = alerted.filter { !$0.hasPrefix(provider + "|") }
    }

    public static func message(_ r: QuotaReading) -> String {
        let name = ["codex": "Codex", "cursor": "Cursor", "qwen": "千问", "gemini": "Gemini", "zcode": "ZCode Coding Plan"][r.provider] ?? r.provider
        let pct = Int((r.remainingPct ?? 0).rounded(.down))
        let window = r.provider == "zcode" ? (r.account.hasSuffix(":5h") ? "五小时" : "本周") : ""
        return "\(name) \(window)额度只剩百分之\(pct)，低于百分之十。"
    }
}

/// Reads the latest Codex CLI rate-limit snapshot from local session logs (no credentials, no network).
public enum CodexQuotaReader {
    public static let tailBytes = 256 * 1024

    public static func read(sessionsRoot: URL, now: Date = .now) -> QuotaReading? {
        guard let file = newestSession(in: sessionsRoot) else { return nil }
        return parse(tail(of: file), readAt: now)
    }

    /// Parses JSONL text; the last line carrying `rate_limits` wins. Remaining = 100 − max used window.
    public static func parse(_ text: String, readAt: Date) -> QuotaReading? {
        for line in text.split(separator: "\n").reversed() where line.contains("\"rate_limits\"") {
            guard let data = line.data(using: .utf8),
                  let obj = try? JSONSerialization.jsonObject(with: data),
                  let limits = find("rate_limits", in: obj) as? [String: Any] else { continue }
            let windows = ["primary", "secondary"].compactMap { limits[$0] as? [String: Any] }
            let used = windows.compactMap { ($0["used_percent"] as? NSNumber)?.doubleValue }
            guard let maxUsed = used.max() else { continue }
            let resets = windows.compactMap { ($0["resets_at"] as? NSNumber)?.doubleValue }.min()
            return QuotaReading(provider: "codex", account: "Codex CLI",
                                remainingPct: min(100, max(0, 100 - maxUsed)),
                                resetsAt: resets.map { Date(timeIntervalSince1970: $0) }, readAt: readAt)
        }
        return nil
    }

    static func find(_ key: String, in obj: Any) -> Any? {
        if let d = obj as? [String: Any] {
            if let v = d[key], !(v is NSNull) { return v }
            for v in d.values { if let f = find(key, in: v) { return f } }
        } else if let a = obj as? [Any] {
            for v in a { if let f = find(key, in: v) { return f } }
        }
        return nil
    }

    static func newestSession(in root: URL) -> URL? {
        let fm = FileManager.default
        guard let e = fm.enumerator(at: root, includingPropertiesForKeys: [.contentModificationDateKey], options: [.skipsHiddenFiles]) else { return nil }
        var best: (URL, Date)?
        for case let url as URL in e where url.pathExtension == "jsonl" {
            let d = (try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
            if best == nil || d > best!.1 { best = (url, d) }
        }
        return best?.0
    }

    static func tail(of url: URL) -> String {
        guard let h = try? FileHandle(forReadingFrom: url) else { return "" }
        defer { try? h.close() }
        let size = (try? h.seekToEnd()) ?? 0
        try? h.seek(toOffset: size > UInt64(tailBytes) ? size - UInt64(tailBytes) : 0)
        return String(decoding: (try? h.readToEnd()) ?? Data(), as: UTF8.self)
    }
}
