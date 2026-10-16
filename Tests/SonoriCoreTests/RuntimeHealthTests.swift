import XCTest
@testable import SonoriCore

/// #141: every threshold is checked at "just within" and "just over" through the
/// pure mapping, the way `MenuBarState.resolve` is tested.
final class RuntimeHealthTests: XCTestCase {
    private let mib: UInt64 = 1_048_576
    private let t0 = Date(timeIntervalSince1970: 1_800_000_000)

    private func sample(at offset: TimeInterval = 3_600, footprint: UInt64 = 100 * 1_048_576, written: Int = 0, p95: TimeInterval? = 0.01,
                        stalls: Int = 0, storage: UInt64? = 1_048_576, reports: Int = 10) -> HealthSample {
        HealthSample(time: t0.addingTimeInterval(offset), footprintBytes: footprint, cpuSeconds: 1, writtenBytes: written, pollP95: p95,
                     stalls: stalls, storageBytes: storage, reports: reports, agents: 1, connections: 1, queue: 0)
    }
    private func breached(_ current: HealthSample, baseline: HealthSample) -> Set<HealthMetricKind> {
        Set(HealthAssessment.evaluate(current: current, baseline: baseline).filter(\.isBreached).map(\.kind))
    }

    func testEachThresholdIsClearJustWithinAndBreachedJustOver() {
        let base = sample(at: 0, written: 1_000, stalls: 2)
        // Absolute-memory cases start from a baseline of the same size as `current`, so the
        // hour growth stays at 0 B (within) / 1 B (over) and only `.footprint` can trip.
        let footprintBase = sample(at: 0, footprint: 300 * mib, written: 1_000, stalls: 2)
        let growthBase = sample(at: 0, footprint: 200 * mib, written: 1_000, stalls: 2)
        let byteAlert: UInt64 = (512 * mib * 90 + 99) / 100 // first byte count at 90 % of 512 MB
        let cases: [(HealthMetricKind, baseline: HealthSample, within: HealthSample, over: HealthSample)] = [
            (.footprint, footprintBase, sample(footprint: 300 * mib), sample(footprint: 300 * mib + 1)),
            (.footprintGrowth, growthBase, sample(footprint: 250 * mib), sample(footprint: 250 * mib + 1)),
            (.writes, base, sample(written: 1_000 + 50 * 1_048_576), sample(written: 1_000 + 50 * 1_048_576 + 1)),
            (.pollP95, base, sample(p95: 0.100), sample(p95: 0.1001)),
            (.stalls, base, sample(stalls: 2 + 5), sample(stalls: 2 + 6)),
            (.storage, base, sample(storage: byteAlert - 1), sample(storage: byteAlert)),
            (.storage, base, sample(reports: 179_999), sample(reports: 180_000)),
        ]
        for (kind, baseline, within, over) in cases {
            XCTAssertEqual(breached(within, baseline: baseline), [], "\(kind) just within")
            XCTAssertEqual(breached(over, baseline: baseline), [kind], "\(kind) just over")
        }
        XCTAssertFalse(HeartbeatJudge.isStall(delay: 0.250))
        XCTAssertTrue(HeartbeatJudge.isStall(delay: 0.2501))
    }

    func testBreachNamesTheMetricAndTheExcessInText() {
        let rows = HealthAssessment.evaluate(current: sample(footprint: 310 * mib, p95: 0.125), baseline: sample(at: 0, footprint: 300 * mib))
        let memory = rows.first { $0.kind == .footprint }
        XCTAssertEqual(memory?.breach, "超出 10.0 MB")
        XCTAssertTrue(memory?.spokenText.contains("内存占用") == true && memory?.spokenText.contains("阈值 ≤ 300.0 MB") == true)
        XCTAssertEqual(rows.first { $0.kind == .pollP95 }?.breach, "超出 25.0 ms")
        let markdown = HealthAssessment.markdown(rows, sampledAt: t0)
        XCTAssertTrue(markdown.hasPrefix("## 运行健康"))
        XCTAssertTrue(markdown.contains("2 项超限"))
        XCTAssertTrue(markdown.contains("内存占用：310.0 MB；阈值 ≤ 300.0 MB；超限：超出 10.0 MB"))
    }

    func testRingHolds1440SamplesAfter20000Writes() {
        var ring = HealthRing()
        for i in 0..<20_000 { ring.append(sample(at: TimeInterval(i * 60))) }
        XCTAssertEqual(ring.count, 1_440)
        XCTAssertEqual(ring.samples.count, 1_440)
        XCTAssertEqual(ring.samples.first?.time, t0.addingTimeInterval(TimeInterval((20_000 - 1_440) * 60)))
        XCTAssertEqual(ring.latest?.time, t0.addingTimeInterval(TimeInterval(19_999 * 60)))
    }

    @MainActor func testSamplerKeepsMinuteCadenceAndMeasuresAgainstTheHourBaseline() {
        let fake = FakeReadings(now: t0)
        let sampler = HealthSampler(probes: HealthProbes(footprint: { 100 * 1_048_576 }, cpuSeconds: { 1 }),
            readings: { HealthAppReadings(writtenBytes: fake.written, pollP95: 0.01, stalls: 0, storageBytes: 1, reports: 1, agents: 1, connections: 1, queue: 0) },
            clock: { fake.now })
        XCTAssertTrue(sampler.sampleIfDue())
        fake.now = t0.addingTimeInterval(59)
        XCTAssertFalse(sampler.sampleIfDue(), "within 60 s no new sample")
        // 1 MB per minute: 30 MB over half an hour is fine, 60 MB over the full hour breaches.
        for minute in 1...60 {
            fake.now = t0.addingTimeInterval(TimeInterval(minute * 60)); fake.written = minute * 1_048_576
            XCTAssertTrue(sampler.sampleIfDue())
            if minute == 30 {
                let writes = sampler.metrics.first { $0.kind == .writes }
                XCTAssertEqual(writes?.title, "收件箱写盘（近 30 分钟）")
                XCTAssertNil(writes?.breach)
            }
        }
        XCTAssertEqual(sampler.metrics.first { $0.kind == .writes }?.breach, "超出 10.0 MB")
        // One minute later the baseline slides to minute 1: 60 MB written since then.
        fake.now = t0.addingTimeInterval(61 * 60); fake.written = 61 * 1_048_576
        XCTAssertTrue(sampler.sampleIfDue())
        XCTAssertEqual(sampler.metrics.first { $0.kind == .writes }?.value, "60.0 MB")
    }

    func testPollP95IsTheNearestRankOverRecentRounds() {
        var window = DurationWindow(capacity: 100)
        for ms in 1...100 { window.record(TimeInterval(ms) / 1000) }
        XCTAssertEqual(window.p95 ?? 0, 0.095, accuracy: 1e-9)
        // Older slow rounds age out of the bounded window.
        for _ in 1...100 { window.record(0.001) }
        XCTAssertEqual(window.p95 ?? 0, 0.001, accuracy: 1e-9)
    }
}

@MainActor private final class FakeReadings {
    var now: Date
    var written = 0
    init(now: Date) { self.now = now }
}
