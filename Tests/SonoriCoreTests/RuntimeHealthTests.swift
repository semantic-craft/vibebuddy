import XCTest
@testable import SonoriCore

/// #141: every threshold is checked at "just within" and "just over" through the
/// pure mapping, the way `MenuBarState.resolve` is tested.
final class RuntimeHealthTests: XCTestCase {
    private let mib: UInt64 = 1_048_576
    private let t0 = Date(timeIntervalSince1970: 1_800_000_000)

    private func sample(at offset: TimeInterval = 3_600, footprint: UInt64 = 100 * 1_048_576, p95: TimeInterval? = 0.01,
                        stalls: Int = 0, reports: Int = 10) -> HealthSample {
        HealthSample(time: t0.addingTimeInterval(offset), footprintBytes: footprint, cpuSeconds: 1, pollP95: p95,
                     stalls: stalls, reports: reports, agents: 1, connections: 1, queue: 0)
    }
    private func breached(_ current: HealthSample, baseline: HealthSample) -> Set<HealthMetricKind> {
        Set(HealthAssessment.evaluate(current: current, baseline: baseline).filter(\.isBreached).map(\.kind))
    }

    func testEachThresholdIsClearJustWithinAndBreachedJustOver() {
        let base = sample(at: 0, stalls: 2)
        // Absolute-memory cases start from a baseline of the same size as `current`, so the
        // hour growth stays at 0 B (within) / 1 B (over) and only `.footprint` can trip.
        let footprintBase = sample(at: 0, footprint: 300 * mib, stalls: 2)
        let growthBase = sample(at: 0, footprint: 200 * mib, stalls: 2)
        let cases: [(HealthMetricKind, baseline: HealthSample, within: HealthSample, over: HealthSample)] = [
            (.footprint, footprintBase, sample(footprint: 300 * mib), sample(footprint: 300 * mib + 1)),
            (.footprintGrowth, growthBase, sample(footprint: 250 * mib), sample(footprint: 250 * mib + 1)),
            (.pollP95, base, sample(p95: 0.100), sample(p95: 0.1001)),
            (.stalls, base, sample(stalls: 2 + 5), sample(stalls: 2 + 6)),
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
        let sampler = HealthSampler(probes: HealthProbes(footprint: { 100 * 1_048_576 + UInt64(fake.footprintMiB) * 1_048_576 }, cpuSeconds: { 1 }),
            readings: { HealthAppReadings(pollP95: 0.01, stalls: fake.stalls, reports: 1, agents: 1, connections: 1, queue: 0) },
            clock: { fake.now })
        XCTAssertTrue(sampler.sampleIfDue())
        fake.now = t0.addingTimeInterval(59)
        XCTAssertFalse(sampler.sampleIfDue(), "within 60 s no new sample")
        // One stall and 1 MB of growth per minute: 3 stalls over half an hour is fine, 6 over the hour breaches.
        for minute in 1...60 {
            fake.now = t0.addingTimeInterval(TimeInterval(minute * 60)); fake.stalls = minute / 10; fake.footprintMiB = minute
            XCTAssertTrue(sampler.sampleIfDue())
            if minute == 30 {
                let stalls = sampler.metrics.first { $0.kind == .stalls }
                XCTAssertEqual(stalls?.title, "主线程卡顿（近 30 分钟）")
                XCTAssertNil(stalls?.breach)
            }
        }
        XCTAssertEqual(sampler.metrics.first { $0.kind == .stalls }?.breach, "超出 1 次")
        // One minute later the baseline slides to minute 1: 60 MB of growth since then.
        fake.now = t0.addingTimeInterval(61 * 60); fake.stalls = 6; fake.footprintMiB = 67
        XCTAssertTrue(sampler.sampleIfDue())
        XCTAssertEqual(sampler.metrics.first { $0.kind == .footprintGrowth }?.value, "66.0 MB")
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

private final class FakeReadings: @unchecked Sendable {
    var now: Date
    var stalls = 0
    var footprintMiB = 0
    init(now: Date) { self.now = now }
}
