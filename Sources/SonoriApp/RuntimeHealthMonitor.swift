import Foundation
import Darwin
import OSLog
import MetricKit
import SonoriCore

/// Runtime health self-check (#141): owns the sampler, the main-thread heartbeat
/// watchdog and (outside isolated instances) the MetricKit subscription.
/// It has no reference to the player or queue: breaches are displayed only.
@MainActor final class RuntimeHealthMonitor {
    let sampler: HealthSampler
    private final class CountsState {
        var counts: InboxHistoryCounts?
        var failure: String?
    }
    private let countsState: CountsState
    private weak var store: InboxStore?
    private var sampling = false
    private let watchdog: MainThreadWatchdog
    private var diagnostics: MetricDiagnosticsSubscriber?
    private let subscribeMetricKit: Bool

    /// `writtenBytes` reads the #136 writer counter (`InboxStore.writtenBytes`).
    init(store: InboxStore, pollP95: @escaping @MainActor () -> TimeInterval?, subscribeMetricKit: Bool,
         probes: HealthProbes = ProcessHealthProbes.live, clock: @escaping @MainActor () -> Date = { .now },
         thresholds: HealthThresholds = .standard) {
        self.subscribeMetricKit = subscribeMetricKit
        self.store = store
        let countsState = CountsState()
        self.countsState = countsState
        let watchdog = MainThreadWatchdog()
        self.watchdog = watchdog
        sampler = HealthSampler(probes: probes, readings: { [weak store] in
            guard let store else { return HealthAppReadings(writtenBytes: 0, pollP95: nil, stalls: watchdog.stalls, storageBytes: nil, reports: 0, agents: 0, connections: 0, queue: 0) }
            let snapshot = store.snapshot
            var readings = HealthAppReadings(writtenBytes: store.writtenBytes, pollP95: pollP95(), stalls: watchdog.stalls,
                storageBytes: ProcessHealthProbes.storageBytes(store: store.fileURL),
                reports: countsState.counts?.total ?? snapshot.reports.count, agents: snapshot.agents.count, connections: snapshot.connections.count, queue: snapshot.queue.count)
            readings.historyCounts = countsState.counts
            readings.historyFailure = countsState.failure
            return readings
        }, clock: clock, thresholds: thresholds)
    }
    func sampleIfDue() async -> Bool {
        guard !sampling, sampler.isDue, let store else { return false }
        sampling = true
        defer { sampling = false }
        do { countsState.counts = try await store.historyCounts(); countsState.failure = nil }
        catch { countsState.counts = nil; countsState.failure = String(describing: error) }
        return sampler.sampleIfDue()
    }
    func start() {
        watchdog.start()
        if subscribeMetricKit, diagnostics == nil {
            let subscriber = MetricDiagnosticsSubscriber()
            MXMetricManager.shared.add(subscriber)
            diagnostics = subscriber
        }
    }
    func stop() {
        watchdog.stop()
        if let diagnostics { MXMetricManager.shared.remove(diagnostics); self.diagnostics = nil }
    }
}

enum ProcessHealthProbes {
    static let live = HealthProbes(footprint: { ProcessHealthProbes.footprint() }, cpuSeconds: { ProcessHealthProbes.cpuSeconds() })

    /// `phys_footprint`, the figure Activity Monitor shows as Memory.
    static func footprint() -> UInt64? {
        var usage = rusage_info_v4()
        let result = withUnsafeMutablePointer(to: &usage) { pointer in
            pointer.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(getpid(), RUSAGE_INFO_V4, $0) }
        }
        return result == 0 ? usage.ri_phys_footprint : nil
    }

    /// User plus system CPU time of this process.
    static func cpuSeconds() -> TimeInterval? {
        var usage = rusage()
        guard getrusage(RUSAGE_SELF, &usage) == 0 else { return nil }
        func seconds(_ t: timeval) -> TimeInterval { TimeInterval(t.tv_sec) + TimeInterval(t.tv_usec) / 1_000_000 }
        return seconds(usage.ru_utime) + seconds(usage.ru_stime)
    }

    /// SQLite store plus its WAL (#137), or a v4 manifest plus its content-addressed
    /// body files (`<name>.bodies-*.json`; `.migrated-*` backups are not counted).
    static func storageBytes(store url: URL) -> UInt64? {
        let directory = url.deletingLastPathComponent()
        guard let names = try? FileManager.default.contentsOfDirectory(atPath: directory.path) else { return nil }
        let prefix = url.lastPathComponent
        var total: UInt64 = 0
        for name in names where name == prefix || name == prefix + "-wal"
            || (name.hasPrefix(prefix + ".bodies-") && name.hasSuffix(".json")) {
            let size = (try? FileManager.default.attributesOfItem(atPath: directory.appendingPathComponent(name).path))?[.size] as? NSNumber
            total += size?.uint64Value ?? 0
        }
        return total
    }
}

/// A background timer posts one heartbeat per second to the main queue; a heartbeat
/// that runs more than 250 ms late counts as one stall. While a heartbeat is still
/// waiting no new one is posted, so one long hang counts once rather than once per second.
final class MainThreadWatchdog: @unchecked Sendable {
    private let queue = DispatchQueue(label: "sonori.health-heartbeat", qos: .utility)
    private let lock = NSLock()
    private var timer: DispatchSourceTimer?
    private var outstanding = false
    private var count = 0
    var stalls: Int { lock.withLock { count } }

    func start() {
        lock.withLock {
            guard timer == nil else { return }
            let source = DispatchSource.makeTimerSource(queue: queue)
            source.schedule(deadline: .now() + 1, repeating: 1, leeway: .milliseconds(100))
            source.setEventHandler { [weak self] in self?.beat() }
            timer = source
            source.resume()
        }
    }
    func stop() { lock.withLock { timer?.cancel(); timer = nil } }

    private func beat() {
        let posted = lock.withLock { () -> Bool in
            guard !outstanding else { return false }
            outstanding = true; return true
        }
        guard posted else { return }
        let sent = DispatchTime.now()
        DispatchQueue.main.async { [weak self] in
            let delay = TimeInterval(DispatchTime.now().uptimeNanoseconds - sent.uptimeNanoseconds) / 1_000_000_000
            self?.lock.withLock {
                self?.outstanding = false
                if HeartbeatJudge.isStall(delay: delay) { self?.count += 1 }
            }
        }
    }
}

/// Writes summaries of MetricKit hang, CPU and disk-write diagnostics to OSLog,
/// at most one entry per category per minute (the existing `SourceLogLimiter`).
final class MetricDiagnosticsSubscriber: NSObject, MXMetricManagerSubscriber, @unchecked Sendable {
    private let lock = NSLock()
    private var limiter = SourceLogLimiter()
    private let logger = Logger(subsystem: "Sonori", category: "Health")

    func didReceive(_ payloads: [MXDiagnosticPayload]) {
        for payload in payloads {
            log("metrickit.hang", count: payload.hangDiagnostics?.count ?? 0)
            log("metrickit.cpu", count: payload.cpuExceptionDiagnostics?.count ?? 0)
            log("metrickit.disk-write", count: payload.diskWriteExceptionDiagnostics?.count ?? 0)
        }
    }

    private func log(_ category: String, count: Int) {
        guard count > 0, lock.withLock({ limiter.shouldLog(category, now: .now) }) else { return }
        logger.error("MetricKit diagnostic \(category, privacy: .public): \(count, privacy: .public) item(s)")
    }
}
