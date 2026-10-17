import Foundation

/// Runtime health self-check (#141). Probes and the clock are injected so every
/// threshold is testable without waiting; thresholds are a pure mapping.
/// Breaches are displayed only: nothing here can speak or touch the playback queue.

public let healthMiB: Double = 1_048_576

/// One minute-level sample. Write bytes and main-thread stalls are cumulative
/// process totals; per-hour figures are derived from the difference to a baseline.
public struct HealthSample: Equatable, Sendable {
    public var time: Date
    public var footprintBytes: UInt64?
    public var cpuSeconds: TimeInterval?
    /// `InboxStore.writtenBytes` (the #136 writer counter), cumulative.
    public var writtenBytes: Int
    public var pollP95: TimeInterval?
    /// Heartbeats that ran more than 250 ms late, cumulative.
    public var stalls: Int
    public var historyCounts: InboxHistoryCounts?
    public var historyFailure: String?
    public var storageBytes: UInt64?
    public var reports: Int
    public var agents: Int
    public var connections: Int
    public var queue: Int
    public init(time: Date, footprintBytes: UInt64?, cpuSeconds: TimeInterval?, writtenBytes: Int, pollP95: TimeInterval?,
                stalls: Int, storageBytes: UInt64?, reports: Int, agents: Int, connections: Int, queue: Int) {
        self.time = time; self.footprintBytes = footprintBytes; self.cpuSeconds = cpuSeconds; self.writtenBytes = writtenBytes
        self.pollP95 = pollP95; self.stalls = stalls; self.storageBytes = storageBytes
        self.reports = reports; self.agents = agents; self.connections = connections; self.queue = queue
    }
}

public struct HealthThresholds: Equatable, Sendable {
    public var footprintBytes: UInt64 = 300 * 1_048_576
    public var footprintGrowthPerHour: UInt64 = 50 * 1_048_576
    public var writtenBytesPerHour: Int = 50 * 1_048_576
    public var pollP95: TimeInterval = 0.100
    public var stallsPerHour: Int = 5
    /// #135 storage safety limit: 512 MB or 200,000 report rows, whichever comes first.
    public var storageLimitBytes: UInt64 = 512 * 1_048_576
    public var storageLimitReports: Int = 200_000
    /// Alert once storage reaches this percentage of the safety limit (integer
    /// arithmetic, so the boundary is exact).
    public var storageAlertPercent: Int = 90
    public init() {}
    public static let standard = HealthThresholds()
}

public enum HealthMetricKind: String, Sendable, CaseIterable {
    case footprint, footprintGrowth, writes, pollP95, stalls, storage, cpu, counts
}

public struct HealthMetric: Equatable, Sendable, Identifiable {
    public var kind: HealthMetricKind
    public var title: String
    public var value: String
    /// Empty for informational rows without a threshold (CPU time, counts).
    public var threshold: String
    /// Which limit was exceeded and by how much; nil when within the threshold.
    public var breach: String?
    public var id: String { kind.rawValue }
    public var isBreached: Bool { breach != nil }
    /// One sentence for VoiceOver and Markdown; never relies on color.
    public var spokenText: String {
        var text = "\(title)：\(value)"
        if !threshold.isEmpty { text += "；阈值 \(threshold)" }
        text += breach.map { "；超限：\($0)" } ?? (threshold.isEmpty ? "" : "；正常")
        return text
    }
}

public enum HealthAssessment {
    /// Pure mapping from the latest sample and its one-hour baseline to display rows.
    /// `baseline` is the sample closest to one hour earlier (or the oldest available);
    /// with less than an hour of data the deltas cover the shorter span.
    public static func evaluate(current: HealthSample, baseline: HealthSample?, thresholds t: HealthThresholds = .standard) -> [HealthMetric] {
        let span = baseline.map { current.time.timeIntervalSince($0.time) } ?? 0
        let window = span >= 3_540 || baseline == nil ? "近 1 小时" : "近 \(max(1, Int((span / 60).rounded()))) 分钟"
        var rows: [HealthMetric] = []

        if let footprint = current.footprintBytes {
            rows.append(HealthMetric(kind: .footprint, title: "内存占用", value: mb(footprint), threshold: "≤ \(mb(t.footprintBytes))",
                breach: footprint > t.footprintBytes ? "超出 \(mb(footprint - t.footprintBytes))" : nil))
        } else {
            rows.append(HealthMetric(kind: .footprint, title: "内存占用", value: "不可读", threshold: "≤ \(mb(t.footprintBytes))", breach: nil))
        }

        if let now = current.footprintBytes, let then = baseline?.footprintBytes {
            let growth = now > then ? now - then : 0
            rows.append(HealthMetric(kind: .footprintGrowth, title: "内存增长（\(window)）", value: mb(growth), threshold: "≤ \(mb(t.footprintGrowthPerHour))",
                breach: growth > t.footprintGrowthPerHour ? "超出 \(mb(growth - t.footprintGrowthPerHour))" : nil))
        } else {
            rows.append(HealthMetric(kind: .footprintGrowth, title: "内存增长（\(window)）", value: "样本不足", threshold: "≤ \(mb(t.footprintGrowthPerHour))", breach: nil))
        }

        let written = max(0, current.writtenBytes - (baseline?.writtenBytes ?? current.writtenBytes))
        rows.append(HealthMetric(kind: .writes, title: "收件箱写盘（\(window)）", value: mb(UInt64(written)), threshold: "≤ \(mb(UInt64(t.writtenBytesPerHour)))",
            breach: written > t.writtenBytesPerHour ? "超出 \(mb(UInt64(written - t.writtenBytesPerHour)))" : nil))

        if let p95 = current.pollP95 {
            rows.append(HealthMetric(kind: .pollP95, title: "轮询每轮耗时 p95", value: ms(p95), threshold: "≤ \(ms(t.pollP95))",
                breach: p95 > t.pollP95 ? "超出 \(ms(p95 - t.pollP95))" : nil))
        } else {
            rows.append(HealthMetric(kind: .pollP95, title: "轮询每轮耗时 p95", value: "尚无轮询", threshold: "≤ \(ms(t.pollP95))", breach: nil))
        }

        let stalls = max(0, current.stalls - (baseline?.stalls ?? current.stalls))
        rows.append(HealthMetric(kind: .stalls, title: "主线程卡顿（\(window)）", value: "\(stalls) 次", threshold: "≤ \(t.stallsPerHour) 次",
            breach: stalls > t.stallsPerHour ? "超出 \(stalls - t.stallsPerHour) 次" : nil))

        // Smallest value that reaches the alert percentage (ceiling division).
        let byteAlert = (t.storageLimitBytes * UInt64(t.storageAlertPercent) + 99) / 100
        let rowAlert = (t.storageLimitReports * t.storageAlertPercent + 99) / 100
        var storageBreaches: [String] = []
        if let bytes = current.storageBytes, bytes >= byteAlert {
            storageBreaches.append("大小达到上限的 \(percent(Double(bytes) / Double(t.storageLimitBytes)))")
        }
        if current.reports >= rowAlert {
            storageBreaches.append("回报条数达到上限的 \(percent(Double(current.reports) / Double(t.storageLimitReports)))")
        }
        if current.historyFailure != nil { storageBreaches.append("回报统计不可用，请重试") }
        let size = current.storageBytes.map(mb) ?? "大小不可读"
        let reportText = current.historyFailure != nil ? "回报条数不可用" : "回报 \(current.reports) 条"
        let tiers = current.historyCounts.map { "（热区 \($0.hot)，冷区 \($0.cold)）" } ?? ""
        rows.append(HealthMetric(kind: .storage, title: "收件箱存储", value: "\(size)，\(reportText)\(tiers)",
            threshold: "< 上限的 \(t.storageAlertPercent)%（\(mb(t.storageLimitBytes)) 或 \(t.storageLimitReports) 条）",
            breach: storageBreaches.isEmpty ? nil : storageBreaches.joined(separator: "；")))

        let cpu = current.cpuSeconds.map { String(format: "%.1f 秒", $0) } ?? "不可读"
        rows.append(HealthMetric(kind: .cpu, title: "CPU 时间（进程累计）", value: cpu, threshold: "", breach: nil))
        rows.append(HealthMetric(kind: .counts, title: "收件箱条数", value: "\(reportText)\(tiers)、档案 \(current.agents)、连接 \(current.connections)、待播 \(current.queue)", threshold: "", breach: nil))
        return rows
    }

    public static func markdown(_ metrics: [HealthMetric], sampledAt: Date?) -> String {
        var lines = ["## 运行健康", ""]
        guard let sampledAt, !metrics.isEmpty else { return (lines + ["- 尚未采样", ""]).joined(separator: "\n") }
        let breached = metrics.filter(\.isBreached)
        lines.append("采样时间：\(ISO8601DateFormatter().string(from: sampledAt))；\(breached.isEmpty ? "全部在阈值内" : "\(breached.count) 项超限")。超限只在界面显示，不出声、不自动重启。")
        lines.append("")
        lines += metrics.map { "- " + $0.spokenText }
        lines.append("")
        return lines.joined(separator: "\n")
    }

    static func mb(_ bytes: UInt64) -> String { String(format: "%.1f MB", Double(bytes) / healthMiB) }
    static func ms(_ seconds: TimeInterval) -> String { String(format: "%.1f ms", seconds * 1000) }
    static func percent(_ fraction: Double) -> String { String(format: "%.0f%%", fraction * 100) }
}

/// Main-thread heartbeat judgement: a heartbeat posted from the background that
/// runs more than 250 ms after it was posted counts as one stall.
public enum HeartbeatJudge {
    public static let stallThreshold: TimeInterval = 0.250
    public static func isStall(delay: TimeInterval) -> Bool { delay > stallThreshold }
}

/// Fixed-capacity ring of minute samples (24 h = 1,440). Memory only, never persisted.
public struct HealthRing: Sendable {
    public let capacity: Int
    private var storage: [HealthSample] = []
    private var start = 0
    public init(capacity: Int = 1_440) { self.capacity = max(1, capacity); storage.reserveCapacity(self.capacity) }
    public var count: Int { storage.count }
    public mutating func append(_ sample: HealthSample) {
        if storage.count < capacity { storage.append(sample) }
        else { storage[start] = sample; start = (start + 1) % capacity }
    }
    /// Oldest first.
    public var samples: [HealthSample] { Array(storage[start...] + storage[..<start]) }
    public var latest: HealthSample? { storage.isEmpty ? nil : storage[(start + storage.count - 1) % storage.count] }
    /// The newest sample at least one hour older than `time`, else the oldest sample.
    public func baseline(before time: Date) -> HealthSample? {
        let ordered = samples
        return ordered.last { time.timeIntervalSince($0.time) >= 3_600 } ?? ordered.first
    }
}

/// Bounded window of recent poll-round durations; p95 by nearest rank.
public struct DurationWindow: Sendable {
    public let capacity: Int
    private var values: [TimeInterval] = []
    public init(capacity: Int = 120) { self.capacity = max(1, capacity) }
    public mutating func record(_ seconds: TimeInterval) {
        values.append(seconds)
        if values.count > capacity { values.removeFirst(values.count - capacity) }
    }
    public var p95: TimeInterval? {
        guard !values.isEmpty else { return nil }
        let sorted = values.sorted()
        let rank = Int((0.95 * Double(sorted.count)).rounded(.up))
        return sorted[max(0, min(sorted.count - 1, rank - 1))]
    }
}

public struct HealthProbes: Sendable {
    public var footprint: @Sendable () -> UInt64?
    public var cpuSeconds: @Sendable () -> TimeInterval?
    public init(footprint: @escaping @Sendable () -> UInt64?, cpuSeconds: @escaping @Sendable () -> TimeInterval?) {
        self.footprint = footprint; self.cpuSeconds = cpuSeconds
    }
}

/// App-owned readings the sampler cannot take itself (MainActor state).
public struct HealthAppReadings: Sendable {
    public var writtenBytes: Int
    public var pollP95: TimeInterval?
    public var stalls: Int
    public var historyCounts: InboxHistoryCounts?
    public var historyFailure: String?
    public var storageBytes: UInt64?
    public var reports: Int, agents: Int, connections: Int, queue: Int
    public init(writtenBytes: Int, pollP95: TimeInterval?, stalls: Int, storageBytes: UInt64?, reports: Int, agents: Int, connections: Int, queue: Int) {
        self.writtenBytes = writtenBytes; self.pollP95 = pollP95; self.stalls = stalls; self.storageBytes = storageBytes
        self.reports = reports; self.agents = agents; self.connections = connections; self.queue = queue
    }
}

/// Samples at most once per `interval` (60 s) into the ring and re-evaluates.
@MainActor public final class HealthSampler {
    public let interval: TimeInterval
    public let thresholds: HealthThresholds
    public private(set) var ring: HealthRing
    public private(set) var metrics: [HealthMetric] = []
    private let probes: HealthProbes
    private let readings: @MainActor () -> HealthAppReadings
    private let clock: @MainActor () -> Date
    public init(probes: HealthProbes, readings: @escaping @MainActor () -> HealthAppReadings, clock: @escaping @MainActor () -> Date = { .now },
                interval: TimeInterval = 60, capacity: Int = 1_440, thresholds: HealthThresholds = .standard) {
        self.probes = probes; self.readings = readings; self.clock = clock
        self.interval = interval; self.thresholds = thresholds; ring = HealthRing(capacity: capacity)
    }
    public var lastSampleAt: Date? { ring.latest?.time }
    public var isDue: Bool { ring.latest.map { clock().timeIntervalSince($0.time) >= interval } ?? true }
    /// Takes a sample when none exists yet or the last one is `interval` old.
    @discardableResult public func sampleIfDue() -> Bool {
        let now = clock()
        if let last = ring.latest?.time, now.timeIntervalSince(last) < interval { return false }
        let r = readings()
        var sample = HealthSample(time: now, footprintBytes: probes.footprint(), cpuSeconds: probes.cpuSeconds(), writtenBytes: r.writtenBytes,
            pollP95: r.pollP95, stalls: r.stalls, storageBytes: r.storageBytes, reports: r.reports, agents: r.agents, connections: r.connections, queue: r.queue)
        sample.historyCounts = r.historyCounts
        sample.historyFailure = r.historyFailure
        let baseline = ring.baseline(before: now)
        ring.append(sample)
        metrics = HealthAssessment.evaluate(current: sample, baseline: baseline, thresholds: thresholds)
        return true
    }
    public var markdown: String { HealthAssessment.markdown(metrics, sampledAt: lastSampleAt) }
}
