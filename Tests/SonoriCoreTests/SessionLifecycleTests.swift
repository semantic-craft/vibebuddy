import XCTest
import CSQLite
@testable import SonoriCore

@MainActor final class SessionLifecycleTests: XCTestCase {
    private func execSQL(_ dbURL: URL, _ sql: String) {
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(dbURL.path, &db), SQLITE_OK)
        defer { sqlite3_close(db) }
        XCTAssertEqual(sqlite3_exec(db, sql, nil, nil, nil), SQLITE_OK, String(cString: sqlite3_errmsg(db)))
    }

    func testSevenThirtyDayBoundariesExemptionsAndHistorySurviveReload() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Lifecycle-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let url = folder.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        let start = Date(timeIntervalSince1970: 1_800_000_000), day: TimeInterval = 86_400
        func add(_ name: String, source: String = "codex", report: Bool = true) throws -> AgentProfile {
            var profile = store.newProfile(id: .init(source: source, accountScope: "fixture", stableAgentID: name), name: name, availableVoices: [])
            profile.joinedAt = start
            try store.save(profile)
            if report { try store.receive(Report(nativeID: "fixture", agent: profile.id, text: "fixture", occurredAt: start, receivedAt: start), historical: true) }
            return profile
        }
        let ordinary = try add("ordinary"), empty = try add("empty", source: "cursor", report: false)
        let pinned = try add("pinned", source: "antigravity"), override = try add("override")
        let renamed = try add("renamed"), grok = try add("bot", source: "grok-bot-cache"), bot2 = try add("sender", source: "grok-bot-cache")
        try store.setOverrides(true, for: override.id)
        try store.setOverrides(false, for: override.id) // Ever customized remains protected.
        try store.editAgent(renamed.id, name: "My session", avatar: "", department: "未分组")
        try store.cleanUpSessions(now: start.addingTimeInterval(7 * day - 1), pinned: [pinned.id])
        XCTAssertFalse(store.snapshot.agents.contains { $0.sessionEnded == true })
        try store.cleanUpSessions(now: start.addingTimeInterval(7 * day), pinned: [pinned.id])
        XCTAssertEqual(Set(store.snapshot.agents.filter { $0.sessionEnded == true }.map(\.id)), [ordinary.id, empty.id])
        try store.cleanUpSessions(now: start.addingTimeInterval(30 * day - 1), pinned: [pinned.id])
        XCTAssertEqual(store.snapshot.agents.count, 7)
        try store.cleanUpSessions(now: start.addingTimeInterval(30 * day), pinned: [pinned.id])
        XCTAssertEqual(Set(store.snapshot.agents.map(\.id)), [pinned.id, override.id, renamed.id, grok.id, bot2.id])
        let restored = try InboxStore(url: url)
        XCTAssertEqual(restored.snapshot.reports.count, 6)
        XCTAssertEqual(restored.historicalName(for: ordinary.id), "ordinary")
        XCTAssertEqual(restored.snapshot.reports.first?.agent.source, "codex")
        try restored.enqueue(try XCTUnwrap(restored.snapshot.reports.first?.id))
        XCTAssertEqual(restored.snapshot.queue.first?.name, "ordinary")
        XCTAssertFalse(restored.snapshot.agents.contains { $0.id == ordinary.id })
    }

    func testNewReportReactivatesAndRestartsClockWithoutDuplicateExtendingLifetime() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Lifecycle-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let store = try InboxStore(url: folder.appendingPathComponent("inbox.json"))
        let start = Date(timeIntervalSince1970: 1_800_000_000), day: TimeInterval = 86_400
        let profile = store.newProfile(id: .init(source: "cursor", accountScope: "fixture", stableAgentID: "clock"), name: "Clock", availableVoices: [])
        try store.save(profile)
        try store.cleanUpSessions(now: start) // No-report legacy follower gets a persisted anchor.
        try store.cleanUpSessions(now: start.addingTimeInterval(7 * day))
        XCTAssertEqual(store.snapshot.agents.first?.sessionEnded, true)
        let report = Report(nativeID: "new", agent: profile.id, text: "new", occurredAt: start, receivedAt: start.addingTimeInterval(8 * day))
        try store.receive(report, historical: true)
        XCTAssertEqual(store.snapshot.agents.first?.sessionEnded, false)
        XCTAssertFalse(try store.receive(report, historical: true))
        try store.cleanUpSessions(now: start.addingTimeInterval(15 * day - 1))
        XCTAssertEqual(store.snapshot.agents.first?.sessionEnded, false)
        try store.cleanUpSessions(now: start.addingTimeInterval(15 * day))
        XCTAssertEqual(store.snapshot.agents.first?.sessionEnded, true)
        let legacy = try JSONDecoder().decode(SourcePreferences.self, from: Data(#"{"automaticDiscovery":false,"disabledSources":[]}"#.utf8))
        XCTAssertTrue([SourceKind.codex, .cursor, .antigravity].allSatisfy(legacy.automaticallyReceives))
        XCTAssertFalse(legacy.automaticallyReceives(.grok))
    }

    func testThreeConditionsDeleteOnlyWhenAllHoldAndKeepEachCounterexample() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Lifecycle-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let store = try InboxStore(url: folder.appendingPathComponent("inbox-v1.json"),
                                   database: folder.appendingPathComponent("inbox.sqlite"))
        store.isPinned = { _ in false }
        let now = Date(timeIntervalSince1970: 1_800_000_000), day: TimeInterval = 86_400
        let oldDate = now.addingTimeInterval(-35 * day)

        func makeSession(_ id: String) -> AgentProfile {
            var profile = store.newProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: id), name: id, availableVoices: [])
            profile.joinedAt = oldDate
            return profile
        }
        let deleted = makeSession("deleted")
        var customized = makeSession("customized")
        customized.automatic = false
        let coldRecent = makeSession("cold-recent")
        let activeConn = makeSession("active-conn")
        let warmConn = makeSession("warm-conn")
        let chatty = AgentProfile(id: .init(source: "grok-bot-cache", accountScope: "fixture", stableAgentID: "chatty"),
                                  name: "chatty", voice: store.defaultVoice)
        for profile in [deleted, customized, coldRecent, activeConn, warmConn, chatty] { try store.save(profile) }

        var oldConnection = SourceConnection(path: "/tmp/deleted.jsonl", scope: "fixture", sessionID: deleted.id.stableAgentID, source: "codex")
        oldConnection.createdAt = oldDate
        var activeConnection = SourceConnection(path: "/tmp/active.jsonl", scope: "fixture", sessionID: activeConn.id.stableAgentID, source: "codex")
        activeConnection.createdAt = now.addingTimeInterval(-30)
        var warmConnection = SourceConnection(path: "/tmp/warm.jsonl", scope: "fixture", sessionID: warmConn.id.stableAgentID, source: "codex")
        warmConnection.createdAt = now.addingTimeInterval(-10 * 60)

        let recentColdReport = Report(nativeID: "recent", agent: coldRecent.id, text: "cold report",
                                      occurredAt: now.addingTimeInterval(-5 * day), receivedAt: now.addingTimeInterval(-5 * day))
        let fillerReports = (0..<2000).map { i in
            Report(nativeID: "f-\(i)", agent: chatty.id, text: "filler",
                   occurredAt: now.addingTimeInterval(-Double(i)), receivedAt: now.addingTimeInterval(-Double(i)))
        }
        try store.update { state in
            state.connections = [oldConnection, activeConnection, warmConnection]
            state.reports = [recentColdReport] + fillerReports
        }
        XCTAssertFalse(store.snapshot.reports.contains { $0.agent == coldRecent.id })

        try store.cleanUpSessions(now: now)
        XCTAssertEqual(Set(store.snapshot.agents.map(\.id)),
                       [customized.id, coldRecent.id, activeConn.id, warmConn.id, chatty.id])
    }

    func testEachSavedCustomizationRetainsProfilePastThirtyDays() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Lifecycle-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let url = folder.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        let start = Date(timeIntervalSince1970: 1_800_000_000), day: TimeInterval = 86_400

        func makeSession(_ id: String, source: String = "codex") -> AgentProfile {
            var profile = store.newProfile(id: .init(source: source, accountScope: "fixture", stableAgentID: id), name: id, availableVoices: [])
            profile.joinedAt = start
            return profile
        }
        let plain = makeSession("plain")
        var voiced = makeSession("voiced")
        var nicknamed = makeSession("nicknamed")
        nicknamed.name = "我的专属会话"
        let pinnedOnce = makeSession("pinned-once")
        let underPinnedSpeaker = makeSession("under-pinned-speaker", source: "cursor")
        var muted = makeSession("muted")
        muted.automatic = false
        var styled = makeSession("styled")

        for profile in [plain, voiced, nicknamed, pinnedOnce, underPinnedSpeaker, muted, styled] {
            try store.save(profile)
        }
        voiced.voice = VoiceProfile(voiceID: "custom-voice", language: "en-US")
        try store.save(voiced)
        styled.voice.style = "concise"
        try store.save(styled)
        try store.cleanUpSessions(now: start, pinned: [pinnedOnce.id])

        try store.cleanUpSessions(now: start.addingTimeInterval(30 * day), pinned: [.platformSpeaker("cursor")])
        XCTAssertEqual(Set(store.snapshot.agents.map(\.id)),
                       [voiced.id, nicknamed.id, pinnedOnce.id, underPinnedSpeaker.id, muted.id, styled.id])
    }

    func testLegacyProfilesWithoutOverridesFlagAreJudgedByActualSavedChoices() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Lifecycle-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        let url = folder.appendingPathComponent("inbox.json")
        let store = try InboxStore(url: url)
        let now = Date(timeIntervalSince1970: 1_800_000_000), day: TimeInterval = 86_400
        let oldDate = now.addingTimeInterval(-35 * day)

        var legacyPlain = AgentProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "legacy-plain"),
                                       name: "legacy-plain", voice: store.defaultVoice)
        legacyPlain.joinedAt = oldDate
        var legacyVoiced = AgentProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "legacy-voiced"),
                                        name: "legacy-voiced", voice: VoiceProfile(voiceID: "custom-voice", language: "ja-JP"))
        legacyVoiced.joinedAt = oldDate
        var legacyStyled = AgentProfile(id: .init(source: "cursor", accountScope: "fixture", stableAgentID: "legacy-styled"),
                                        name: "legacy-styled", voice: store.defaultVoice)
        legacyStyled.voice.style = "warm"
        legacyStyled.joinedAt = oldDate

        try store.update { $0.agents = [legacyPlain, legacyVoiced, legacyStyled] }
        let reopened = try InboxStore(url: url)
        let plainLoaded = try XCTUnwrap(reopened.snapshot.agents.first { $0.id == legacyPlain.id })
        let voicedLoaded = try XCTUnwrap(reopened.snapshot.agents.first { $0.id == legacyVoiced.id })
        let styledLoaded = try XCTUnwrap(reopened.snapshot.agents.first { $0.id == legacyStyled.id })
        XCTAssertNil(plainLoaded.overridesDefaults)
        XCTAssertFalse(plainLoaded.hasOverrides)
        XCTAssertTrue(voicedLoaded.hasOverrides)
        XCTAssertTrue(styledLoaded.hasOverrides)

        try reopened.cleanUpSessions(now: now)
        XCTAssertEqual(Set(reopened.snapshot.agents.map(\.id)), [legacyVoiced.id, legacyStyled.id])
    }

    func testProfileWithRecentReportOnlyInColdZoneIsRetained() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Lifecycle-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let store = try InboxStore(url: folder.appendingPathComponent("inbox-v1.json"),
                                   database: folder.appendingPathComponent("inbox.sqlite"))
        store.isPinned = { _ in false }
        let now = Date(timeIntervalSince1970: 1_800_000_000), day: TimeInterval = 86_400

        var coldRecent = store.newProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "cold-recent"),
                                          name: "cold-recent", availableVoices: [])
        coldRecent.joinedAt = now.addingTimeInterval(-40 * day)
        var coldExpired = store.newProfile(id: .init(source: "cursor", accountScope: "fixture", stableAgentID: "cold-expired"),
                                           name: "cold-expired", availableVoices: [])
        coldExpired.joinedAt = now.addingTimeInterval(-40 * day)
        let filler = AgentProfile(id: .init(source: "grok-bot-cache", accountScope: "fixture", stableAgentID: "filler"),
                                  name: "filler", voice: store.defaultVoice)
        try store.save(coldRecent); try store.save(coldExpired); try store.save(filler)

        let recent = Report(nativeID: "r-recent", agent: coldRecent.id, text: "still within 30d",
                            occurredAt: now.addingTimeInterval(-5 * day), receivedAt: now.addingTimeInterval(-5 * day))
        let expired = Report(nativeID: "r-expired", agent: coldExpired.id, text: "older than 30d",
                             occurredAt: now.addingTimeInterval(-35 * day), receivedAt: now.addingTimeInterval(-35 * day))
        let hotFill = (0..<2000).map { i in
            Report(nativeID: "fill-\(i)", agent: filler.id, text: "fill",
                   occurredAt: now.addingTimeInterval(-Double(i)), receivedAt: now.addingTimeInterval(-Double(i)))
        }
        try store.update { $0.reports = [expired, recent] + hotFill }
        XCTAssertFalse(store.snapshot.reports.contains { $0.agent == coldRecent.id })

        try store.cleanUpSessions(now: now)
        XCTAssertTrue(store.snapshot.agents.contains { $0.id == coldRecent.id })
        XCTAssertNotEqual(store.snapshot.agents.first { $0.id == coldRecent.id }?.sessionEnded, true)
        XCTAssertFalse(store.snapshot.agents.contains { $0.id == coldExpired.id })
    }

    func testColdZoneQueryFailureSkipsProfileDeletionAndRetriesAfterRecovery() throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Lifecycle-\(UUID())")
        defer { try? FileManager.default.removeItem(at: folder) }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let dbURL = folder.appendingPathComponent("inbox.sqlite")
        let store = try InboxStore(url: folder.appendingPathComponent("inbox-v1.json"), database: dbURL)
        store.isPinned = { _ in false }
        let now = Date(timeIntervalSince1970: 1_800_000_000), day: TimeInterval = 86_400

        var coldRecent = store.newProfile(id: .init(source: "codex", accountScope: "fixture", stableAgentID: "cold-recent"),
                                          name: "cold-recent", availableVoices: [])
        coldRecent.joinedAt = now.addingTimeInterval(-40 * day)
        var coldExpired = store.newProfile(id: .init(source: "cursor", accountScope: "fixture", stableAgentID: "cold-expired"),
                                           name: "cold-expired", availableVoices: [])
        coldExpired.joinedAt = now.addingTimeInterval(-40 * day)
        let filler = AgentProfile(id: .init(source: "grok-bot-cache", accountScope: "fixture", stableAgentID: "filler"),
                                  name: "filler", voice: store.defaultVoice)
        try store.save(coldRecent); try store.save(coldExpired); try store.save(filler)

        let recent = Report(nativeID: "r-recent", agent: coldRecent.id, text: "still within 30d",
                            occurredAt: now.addingTimeInterval(-5 * day), receivedAt: now.addingTimeInterval(-5 * day))
        let expired = Report(nativeID: "r-expired", agent: coldExpired.id, text: "older than 30d",
                             occurredAt: now.addingTimeInterval(-35 * day), receivedAt: now.addingTimeInterval(-35 * day))
        let hotFill = (0..<2000).map { i in
            Report(nativeID: "fill-\(i)", agent: filler.id, text: "fill",
                   occurredAt: now.addingTimeInterval(-Double(i)), receivedAt: now.addingTimeInterval(-Double(i)))
        }
        try store.update { $0.reports = [expired, recent] + hotFill }
        XCTAssertFalse(store.snapshot.reports.contains { $0.agent == coldRecent.id })

        execSQL(dbURL, "ALTER TABLE reports RENAME TO reports_unavailable;")
        XCTAssertThrowsError(try store.cleanUpSessions(now: now))
        XCTAssertTrue(store.snapshot.agents.contains { $0.id == coldRecent.id }, "cold-zone query failure must not delete profiles depending on cold-zone judgment")
        XCTAssertTrue(store.snapshot.agents.contains { $0.id == coldExpired.id })
        XCTAssertNotNil(store.persistFailure)

        store.flush()
        XCTAssertNil(store.persistFailure)
        store.persistDelay = 2
        try store.cleanUpSessions(now: now)
        let deadline = Date().addingTimeInterval(2)
        while Date() < deadline && store.persistFailure == nil {
            RunLoop.main.run(until: Date().addingTimeInterval(0.02))
        }
        XCTAssertTrue(store.snapshot.agents.contains { $0.id == coldRecent.id }, "cooperative mode must also skip deletion when cold-zone query fails")
        XCTAssertTrue(store.snapshot.agents.contains { $0.id == coldExpired.id })
        XCTAssertNotNil(store.persistFailure)

        execSQL(dbURL, "ALTER TABLE reports_unavailable RENAME TO reports;")
        store.persistDelay = 0
        try store.cleanUpSessions(now: now)
        XCTAssertNil(store.persistFailure)
        XCTAssertTrue(store.snapshot.agents.contains { $0.id == coldRecent.id })
        XCTAssertFalse(store.snapshot.agents.contains { $0.id == coldExpired.id })
    }
}
