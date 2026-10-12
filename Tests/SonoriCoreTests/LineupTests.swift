import XCTest
@testable import SonoriCore

@MainActor final class LineupTests: XCTestCase {
    func fixture() throws -> (InboxStore, URL) {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriLineup-\(UUID())/inbox-v1.json")
        return (try InboxStore(url: url), url)
    }
    func agent(_ id: String, scope: String = "stub-account") -> AgentProfile {
        AgentProfile(id: AgentIdentity(source: "codex", accountScope: scope, stableAgentID: id), name: "同名 bot", voice: VoiceProfile(voiceID: "stub-\(id)", language: "zh-CN"))
    }
    func voice(_ id: String, provider: String = "system", model: String? = nil) -> LineupVoice {
        LineupVoice(provider: provider, voiceID: id, name: id, language: "ja-JP", model: model)
    }
    func testLegacyV1MigratesWithoutLosingReportsQueueConnectionsOrSettings() throws {
        let (store, url) = try fixture(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        var profile = agent("a"); profile.automatic = false; profile.reading = ReadingSettings()
        try store.save(profile)
        var report = Report(nativeID: "report", agent: profile.id, text: "原文\n第二行", occurredAt: Date(timeIntervalSince1970: 123))
        report.summary = "原摘要"; report.isRead = true; report.textFailure = "stub failure"
        try store.receive(report, historical: true); try store.enqueue(report.id)
        try store.update { $0.connections = [SourceConnection(path: "/stub/source", scope: "stub", sessionID: "a")]; $0.automatic = false; $0.quietHoursEnabled = true }
        var legacy = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
        var agents = try XCTUnwrap(legacy["agents"] as? [[String: Any]])
        for key in ["department", "avatar", "chime", "milestoneRule", "catalogVoice"] { agents[0].removeValue(forKey: key) }
        legacy["agents"] = agents; legacy["version"] = 1
        let data = try JSONSerialization.data(withJSONObject: legacy)
        try data.write(to: url)
        let migrated = try InboxStore(url: url)
        XCTAssertEqual(migrated.snapshot.agents[0].department, "未分组")
        XCTAssertEqual(migrated.snapshot.agents[0].avatar, "")
        XCTAssertEqual(migrated.snapshot.agents[0].chime, "未设置")
        XCTAssertFalse(migrated.snapshot.agents[0].milestoneRule.alwaysRead)
        XCTAssertFalse(migrated.snapshot.agents[0].automatic)
        let saved = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
        for key in legacy.keys where key != "agents" && key != "version" {
            XCTAssertEqual(NSDictionary(dictionary: [key: saved[key]!]), NSDictionary(dictionary: [key: legacy[key]!]), key)
        }
        let newAgents = try XCTUnwrap(saved["agents"] as? [[String: Any]])
        for key in agents[0].keys { XCTAssertEqual(NSDictionary(dictionary: [key: newAgents[0][key]!]), NSDictionary(dictionary: [key: agents[0][key]!]), key) }
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.snapshot.version, 2)
        XCTAssertEqual(reopened.snapshot.reports[0].summary, "原摘要")
        XCTAssertEqual(reopened.snapshot.queue[0].voice, profile.voice)
        XCTAssertTrue(reopened.snapshot.reports[0].isRead)
    }
    func testActualM1EncoderFixtureMigratesLosslessly() throws {
        let (_, url) = try fixture(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let fixtureURL = try XCTUnwrap(Bundle.module.url(forResource: "inbox-v1-m1", withExtension: "json", subdirectory: "Fixtures"))
        let original = try Data(contentsOf: fixtureURL)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try original.write(to: url)
        let old = try XCTUnwrap(JSONSerialization.jsonObject(with: original) as? [String: Any])
        XCTAssertEqual(old["version"] as? Int, 1)
        let store = try InboxStore(url: url)
        let current = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
        XCTAssertEqual(current["version"] as? Int, 2)
        for key in old.keys where key != "version" && key != "agents" {
            XCTAssertEqual(NSDictionary(dictionary: [key: current[key]!]), NSDictionary(dictionary: [key: old[key]!]), key)
        }
        let oldAgents = try XCTUnwrap(old["agents"] as? [[String: Any]])
        let currentAgents = try XCTUnwrap(current["agents"] as? [[String: Any]])
        for index in oldAgents.indices {
            for key in oldAgents[index].keys { XCTAssertEqual(NSDictionary(dictionary: [key: currentAgents[index][key]!]), NSDictionary(dictionary: [key: oldAgents[index][key]!]), key) }
        }
        XCTAssertEqual(store.snapshot.agents.map(\.department), ["未分组", "未分组"])
        let saved = try Data(contentsOf: url)
        _ = try InboxStore(url: url)
        XCTAssertEqual(try JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? NSDictionary, try JSONSerialization.jsonObject(with: saved) as? NSDictionary)
    }
    func testVoiceLanguageConflictDoesNotChangeBindingHistoryOrQueue() throws {
        let (store, url) = try fixture(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        var a = agent("same-id", scope: "a"), b = agent("same-id", scope: "b")
        var reading = ReadingSettings(); reading.language = .zh; a.reading = reading; b.reading = reading
        a.department = "开发"; b.department = "开发"
        try store.save(a); try store.save(b)
        for profile in [a,b] { try store.receive(Report(nativeID: "r", agent: profile.id, text: "原文", occurredAt: .now), historical: false) }
        let before = try Data(contentsOf: url)
        XCTAssertThrowsError(try store.assignVoice(voice("ja-one"), to: a.id)) { error in
            guard case LineupFailure.languageConflict(let identities) = error else { return XCTFail("Expected language conflict") }
            XCTAssertEqual(identities, [a.id])
        }
        XCTAssertEqual(try Data(contentsOf: url), before)
        XCTAssertThrowsError(try store.applyPreset([voice("ja-one"), voice("ja-two")], to: "开发")) { error in
            guard case LineupFailure.languageConflict(let identities) = error else { return XCTFail("Expected language conflict") }
            XCTAssertEqual(identities, [a.id, b.id])
        }
        XCTAssertEqual(try Data(contentsOf: url), before)
        try store.update { state in for index in state.agents.indices { state.agents[index].reading?.language = .original } }
        try store.applyPreset([voice("ja-one"), voice("ja-two")], to: "开发")
        XCTAssertEqual(store.snapshot.agents.map(\.voice.voiceID), ["ja-one", "ja-two"])
        XCTAssertEqual(store.snapshot.queue.map(\.voice.voiceID), ["stub-same-id", "stub-same-id"])
        XCTAssertEqual(store.snapshot.reports.map(\.text), ["原文", "原文"])
    }
    func testMigrationRejectsFutureVersionWithoutOverwritingFile() throws {
        let (_, url) = try fixture(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        var snapshot = InboxSnapshot(); snapshot.version = 999
        let original = try JSONEncoder().encode(snapshot); try original.write(to: url)
        XCTAssertThrowsError(try InboxStore(url: url))
        XCTAssertEqual(try Data(contentsOf: url), original)
    }
    func testMigrationWriteFailurePreservesOriginalV1() throws {
        let (_, url) = try fixture()
        let directory = url.deletingLastPathComponent()
        defer { try? FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: directory.path); try? FileManager.default.removeItem(at: directory) }
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        var snapshot = InboxSnapshot(); snapshot.version = 1
        let original = try JSONEncoder().encode(snapshot); try original.write(to: url)
        try FileManager.default.setAttributes([.posixPermissions: 0o555], ofItemAtPath: directory.path)
        XCTAssertThrowsError(try InboxStore(url: url))
        XCTAssertEqual(try Data(contentsOf: url), original)
    }
    func testSameNameAcrossAccountsHasIndependentVoicesAndImmutableJobs() throws {
        let (store, url) = try fixture(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let a = agent("same-id", scope: "account-a"), b = agent("same-id", scope: "account-b")
        try store.save(a); try store.save(b)
        for profile in [a,b] { try store.receive(Report(nativeID: "r", agent: profile.id, text: "stub", occurredAt: .now), historical: false) }
        try store.assignVoice(voice("system-a"), to: a.id)
        try store.assignVoice(voice("edge-b", provider: "edgeTTS"), to: b.id)
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.snapshot.agents[0].voice.voiceID, "system-a")
        XCTAssertNil(reopened.snapshot.agents[0].catalogVoice)
        XCTAssertEqual(reopened.snapshot.agents[1].catalogVoice?.voiceID, "edge-b")
        XCTAssertEqual(reopened.snapshot.queue.map(\.voice.voiceID), ["stub-same-id", "stub-same-id"])
        XCTAssertTrue(reopened.snapshot.queue.allSatisfy { $0.catalogVoice == nil })
        XCTAssertEqual(AgentIdentity.fromDragToken(a.id.dragToken), a.id)
        XCTAssertNotEqual(a.id.dragToken, b.id.dragToken)
    }
    func testPresetIsDistinctAtomicAndDoesNotTouchOtherDepartmentsOrJobs() throws {
        let (store, url) = try fixture(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        for id in ["a","b","c"] { var profile = agent(id); profile.department = id == "c" ? "其他" : "开发"; try store.save(profile) }
        for profile in store.snapshot.agents { try store.receive(Report(nativeID: "r", agent: profile.id, text: "stub", occurredAt: .now), historical: false) }
        try store.applyPreset([voice("one"), voice("two")], to: "开发")
        XCTAssertEqual(store.snapshot.queue.map(\.voice.voiceID), ["stub-a", "stub-b", "stub-c"])
        XCTAssertEqual(store.snapshot.agents.map(\.voice.voiceID), ["one", "two", "stub-c"])
        let before = try Data(contentsOf: url)
        XCTAssertThrowsError(try store.applyPreset([voice("duplicate"), voice("duplicate", model: "different-model")], to: "开发"))
        XCTAssertEqual(try Data(contentsOf: url), before)
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(Set(reopened.snapshot.agents.filter { $0.department == "开发" }.map(\.voice.voiceID)).count, 2)
    }
    func testFavoritesMetadataAndDepartmentMovesPersistWithoutClobberingVoice() throws {
        let (store, url) = try fixture(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let a = agent("a"); try store.save(a); try store.createDepartment("研究")
        let selected = voice("selected"); try store.assignVoice(selected, to: a.id)
        try store.editAgent(a.id, name: "新昵称", avatar: "🦉", department: "未分组")
        try store.moveAgent(a.id, to: "研究")
        try store.toggleFavorite(selected)
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.snapshot.agents[0].voice.voiceID, "selected")
        XCTAssertEqual(reopened.snapshot.agents[0].department, "研究")
        XCTAssertEqual(reopened.snapshot.agents[0].avatar, "🦉")
        XCTAssertEqual(reopened.snapshot.favoriteVoices, [selected.id])
        let before = try Data(contentsOf: url)
        XCTAssertThrowsError(try reopened.moveAgents([a.id, agent("missing").id], to: "未分组"))
        XCTAssertEqual(try Data(contentsOf: url), before)
    }
}
