import XCTest
@testable import SonoriCore

@MainActor final class LiteStorageTests: XCTestCase {
    let now = Date(timeIntervalSince1970: 1_800_000_000)
    func folder() throws -> URL {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriLite-\(UUID())")
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }
    func profile(_ name: String = "fixture") -> AgentProfile {
        AgentProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: name), name: name, voice: .init(voiceID: "stub", language: "zh-CN"))
    }
    func testRetentionBoundsPinsZeroDatesAndOrphanConnections() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let ordinary = profile(), pinned = profile("pinned")
        try store.update { state in
            state.agents = [ordinary, pinned]
            state.reports = (0..<2010).map { Report(nativeID: "\($0)", agent: ordinary.id, text: "fixture", occurredAt: now, receivedAt: now.addingTimeInterval(-Double($0))) }
            state.reports += [Report(nativeID: "old", agent: ordinary.id, text: "old", occurredAt: now.addingTimeInterval(-31 * 86_400), receivedAt: now.addingTimeInterval(-31 * 86_400)),
                              Report(nativeID: "zero", agent: ordinary.id, text: "zero", occurredAt: Date(timeIntervalSince1970: 0), receivedAt: now),
                              Report(nativeID: "pinned-old", agent: pinned.id, text: "keep", occurredAt: Date(timeIntervalSince1970: 0), receivedAt: .distantPast)]
            state.queue = [SpeechJob(report: state.reports[2010], profile: ordinary)]
            var orphan = SourceConnection(path: "/fixture/orphan", scope: "fixture", sessionID: "orphan")
            orphan.createdAt = now.addingTimeInterval(-31 * 86_400)
            state.connections = [orphan, SourceConnection(path: "/fixture/new", scope: "fixture", sessionID: "new"), SourceConnection(path: "/fixture/used", scope: "fixture", sessionID: ordinary.id.stableAgentID)]
            state.connections[1].createdAt = now
        }
        try store.cleanUpHistory(now: now, pinned: [pinned.id])
        XCTAssertEqual(store.snapshot.reports.count, 2001)
        XCTAssertEqual(store.snapshot.reports.last?.text, "keep")
        XCTAssertEqual(Set(store.snapshot.reports.filter { $0.agent == ordinary.id }.map(\.nativeID)), Set((0..<2000).map(String.init)))
        XCTAssertTrue(store.snapshot.queue.isEmpty)
        XCTAssertEqual(store.snapshot.connections.map(\.path), ["/fixture/new", "/fixture/used"])
        let reopened = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        XCTAssertEqual(reopened.snapshot.reports.count, 2001)
        // A platform pin protects every session, including zero-date legacy reports.
        try reopened.cleanUpHistory(now: now.addingTimeInterval(100 * 86_400), pinned: [ordinary.id.platformSpeakerID, pinned.id])
        XCTAssertEqual(reopened.snapshot.reports.count, 2001)
    }
    func testMigrationPreservesBodiesStateAndRejectsMissingGeneration() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json")
        var legacy = InboxSnapshot(); let agent = profile()
        var report = Report(nativeID: "one", agent: agent.id, text: "原文😀", occurredAt: now, receivedAt: now)
        report.requirementContext = "原始需求"; report.summary = "摘要"; report.isRead = true; report.voiceFallback = "fixture fallback"
        legacy.agents = [agent]; legacy.reports = [report]; legacy.automatic = false
        try JSONEncoder().encode(legacy).write(to: url)
        let migrated = try InboxStore(url: url)
        let reopened = try InboxStore(url: url)
        let encoder = JSONEncoder(); encoder.outputFormatting = [.sortedKeys]
        XCTAssertEqual(try encoder.encode(migrated.snapshot), try encoder.encode(reopened.snapshot))
        XCTAssertEqual(reopened.snapshot.reports.first?.text, report.text)
        XCTAssertEqual(reopened.snapshot.reports.first?.requirementContext, "原始需求")
        XCTAssertEqual(reopened.snapshot.reports.first?.voiceFallback, "fixture fallback")
        XCTAssertEqual(migrated.persistence.bodyWrites, 1)
        let manifest = try JSONDecoder().decode(InboxPersistence.Manifest.self, from: Data(contentsOf: url))
        try FileManager.default.removeItem(at: root.appendingPathComponent(manifest.bodies))
        let before = try Data(contentsOf: url)
        XCTAssertThrowsError(try InboxStore(url: url))
        XCTAssertEqual(try Data(contentsOf: url), before)
    }
    func testStateChangesNeverRewriteBodiesAndNoOpDoesNotWrite() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json"), store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let agent = profile(); try store.save(agent)
        let report = Report(nativeID: "one", agent: agent.id, text: String(repeating: "body", count: 10_000), occurredAt: now, receivedAt: now)
        try store.receive(report, historical: false)
        let bodyWrites = store.persistence.bodyWrites
        try store.markRead(report.id, true)
        let job = try XCTUnwrap(store.snapshot.queue.first)
        try store.started(job); try store.finish(job, state: .played)
        XCTAssertEqual(store.persistence.bodyWrites, bodyWrites)
        let writes = store.persistence.manifestWrites
        try store.markRead(report.id, true)
        XCTAssertEqual(store.persistence.manifestWrites, writes)
        let restored = try InboxStore(url: url)
        XCTAssertTrue(try XCTUnwrap(restored.snapshot.reports.first).isRead)
        XCTAssertEqual(restored.snapshot.reports.first?.playback, .played)
        XCTAssertEqual(restored.snapshot.reports.first?.text, report.text)
    }
    func testFailedManifestCommitKeepsPreviousGenerationAndMemory() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json"), store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let agent = profile(); try store.save(agent)
        let original = Report(nativeID: "original", agent: agent.id, text: "committed", occurredAt: now, receivedAt: now)
        try store.receive(original, historical: true)
        let oldManifest = try Data(contentsOf: url)
        let manifest = try JSONDecoder().decode(InboxPersistence.Manifest.self, from: oldManifest)
        // Inject a real filesystem failure at the manifest target, after the new
        // body generation can be written. The fixture restores the old commit.
        try FileManager.default.removeItem(at: url)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: false)
        XCTAssertThrowsError(try store.receive(Report(nativeID: "new", agent: agent.id, text: "uncommitted", occurredAt: now), historical: true))
        XCTAssertEqual(store.snapshot.reports.map(\.text), ["committed"])
        XCTAssertTrue(FileManager.default.fileExists(atPath: root.appendingPathComponent(manifest.bodies).path))
        try FileManager.default.removeItem(at: url)
        try oldManifest.write(to: url)
        XCTAssertEqual(try InboxStore(url: url).snapshot.reports.map(\.text), ["committed"])
        try store.markRead(original.id, true)
        XCTAssertEqual(try FileManager.default.contentsOfDirectory(at: root, includingPropertiesForKeys: nil).filter { $0.lastPathComponent.contains(".bodies-") }.count, 1)
    }

    func testLegacyTailIDMigrationDoesNotSuppressLaterIdenticalText() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json")), agent = profile()
        try store.save(agent)
        let legacy = Report(nativeID: "line:50:hash", agent: agent.id, text: "done", occurredAt: now)
        try store.receive(legacy, historical: true)
        let tail = Report(nativeID: "byte:5000:hash", agent: agent.id, text: "done", occurredAt: now)
        XCTAssertFalse(try store.receive(tail, historical: true))
        let reopened = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        XCTAssertFalse(try reopened.receive(tail, historical: false))
        XCTAssertTrue(try reopened.receive(Report(nativeID: "byte:7000:hash", agent: agent.id, text: "done", occurredAt: now), historical: false))
        XCTAssertEqual(reopened.snapshot.reports.count, 2)
    }

    /// Reproducible synthetic comparison of the former whole-snapshot writer and
    /// the new writer. Both receive the same data/state transitions; no real inbox.
    func testFixtureDiskComparison() throws {
        let root = try folder(); defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json"), baselineURL = root.appendingPathComponent("baseline.json")
        let encoder = JSONEncoder(); encoder.outputFormatting = [.sortedKeys]
        var fixture = InboxSnapshot(); let agent = profile()
        fixture.agents = [agent]
        fixture.reports = (0..<2400).map { index in
            Report(nativeID: "fixture-\(index)", agent: agent.id, text: String(repeating: "fixture report ", count: 150), occurredAt: now.addingTimeInterval(-Double(index) * 1500), receivedAt: now.addingTimeInterval(-Double(index) * 1500))
        }
        let before = try encoder.encode(fixture)
        try before.write(to: url)
        let store = try InboxStore(url: url)
        try store.cleanUpHistory(now: now)
        let manifestSize = try Data(contentsOf: url).count
        let manifest = try JSONDecoder().decode(InboxPersistence.Manifest.self, from: Data(contentsOf: url))
        let bodySize = try Data(contentsOf: root.appendingPathComponent(manifest.bodies)).count
        let initialBodies = store.persistence.bodyWrites, initialManifests = store.persistence.manifestWrites, initialBytes = store.persistence.bytesWritten
        var baselineBytes = 0
        for i in 0..<20 {
            fixture.reports[i].isRead = true
            let data = try encoder.encode(fixture); try data.write(to: baselineURL, options: .atomic); baselineBytes += data.count
            try store.markRead(fixture.reports[i].id, true)
        }
        XCTAssertEqual(store.persistence.bodyWrites, initialBodies)
        XCTAssertEqual(store.persistence.manifestWrites - initialManifests, 20)
        XCTAssertLessThan(store.persistence.bytesWritten - initialBytes, baselineBytes / 2)
        XCTAssertLessThan(bodySize + manifestSize, before.count)
        let splitBytes = store.persistence.bytesWritten - initialBytes
        let burstBefore = store.persistence.manifestWrites
        store.persistDelay = 2
        for i in 20..<40 { try store.markRead(fixture.reports[i].id, true) }
        store.flush()
        XCTAssertEqual(store.persistence.manifestWrites - burstBefore, 1)
        print("LITE_FIXTURE baselineBytes=\(before.count) retainedReports=\(store.snapshot.reports.count) manifestBytes=\(manifestSize) bodyBytes=\(bodySize) baseline20Writes=20 baseline20WriteBytes=\(baselineBytes) split20ManifestWrites=20 split20BodyWrites=0 split20WriteBytes=\(splitBytes) coalesced20ManifestWrites=1")
    }
}
