import XCTest
@testable import SonoriCore

@MainActor final class LineupTests: XCTestCase {
    func testGrokAssignmentAndPresetPreserveJapaneseReading() throws {
        let (store, url) = try fixture()
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        var profile = agent("japanese")
        var reading = ReadingSettings(); reading.language = .ja; reading.summary = true
        profile.reading = reading; profile.department = "fixture"
        try store.save(profile)
        let ara = LineupVoice(provider: "grok", voiceID: "ara", name: "Ara", language: "zh-CN")
        XCTAssertNoThrow(try store.assignVoice(ara, to: profile.id))
        XCTAssertNoThrow(try store.applyPreset([ara], to: "fixture"))
        XCTAssertEqual(store.snapshot.agents[0].reading, reading)
        XCTAssertTrue(reading.language.accepts(ara.language, provider: ara.provider))
        XCTAssertFalse(reading.language.accepts("zh-CN", provider: "system"))
        XCTAssertFalse(reading.language.accepts("zh-CN", provider: "edgeTTS"))
        let saved = store.snapshot.agents[0].voice.binding(ara)
        XCTAssertEqual(saved.forReading(.ja).voiceID, "ara")
        XCTAssertEqual(saved.forReading(.ja).language, "ja-JP")
        XCTAssertEqual(saved.forReading(.original), saved)
        XCTAssertEqual(saved.forReading(.voice), saved)
        XCTAssertEqual(try InboxStore(url: url).snapshot.agents[0].catalogVoice, ara)
    }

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
    /// The 0.7 import carries speakers, connections and settings into `state.json`; reports and
    /// queued jobs stay behind, and the old file is renamed so the import runs once.
    func testLegacyJSONImportKeepsSpeakersAndSettingsButNoHistory() throws {
        let (_, url) = try fixture(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let directory = url.deletingLastPathComponent()
        let fixtureURL = try XCTUnwrap(Bundle.module.url(forResource: "inbox-v2-m2", withExtension: "json", subdirectory: "Fixtures"))
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try Data(contentsOf: fixtureURL).write(to: url)
        let old = try JSONDecoder().decode(InboxSnapshot.self, from: Data(contentsOf: url))
        XCTAssertEqual(old.version, 2); XCTAssertEqual(old.reports.count, 1); XCTAssertEqual(old.queue.count, 1)
        let state = directory.appendingPathComponent("state.json")
        XCTAssertNotNil(try LegacyInboxImport.run(directory: directory, state: state))
        XCTAssertFalse(FileManager.default.fileExists(atPath: url.path), "the imported file is renamed")
        XCTAssertEqual(try FileManager.default.contentsOfDirectory(atPath: directory.path).filter { $0.hasPrefix("inbox-v1.json.migrated-") }.count, 1)
        let store = try InboxStore(url: state)
        XCTAssertEqual(store.snapshot.agents.map(\.id), old.agents.map(\.id))
        XCTAssertEqual(store.snapshot.agents[0].voice.provider, "openai")
        XCTAssertEqual(store.snapshot.agents[0].voice.voiceID, "coral")
        XCTAssertEqual(store.snapshot.agents[0].voice.model, "stub-model")
        XCTAssertEqual(store.snapshot.agents[0].department, "开发")
        XCTAssertEqual(store.snapshot.agents[1].voice.voiceID, "system-b")
        XCTAssertEqual(store.snapshot.favoriteVoices, old.favoriteVoices)
        XCTAssertEqual(store.snapshot.lineupDepartments, old.lineupDepartments)
        XCTAssertTrue(store.snapshot.reports.isEmpty); XCTAssertTrue(store.snapshot.queue.isEmpty)
        XCTAssertNil(try LegacyInboxImport.run(directory: directory, state: state), "a second launch has nothing to import")
    }
    func testLegacyV1ProfilesGetTheirDefaultsOnImport() throws {
        let (_, url) = try fixture(); defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let directory = url.deletingLastPathComponent()
        let fixtureURL = try XCTUnwrap(Bundle.module.url(forResource: "inbox-v1-m1", withExtension: "json", subdirectory: "Fixtures"))
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try Data(contentsOf: fixtureURL).write(to: url)
        let state = directory.appendingPathComponent("state.json")
        try LegacyInboxImport.run(directory: directory, state: state)
        let store = try InboxStore(url: state)
        XCTAssertEqual(store.snapshot.agents.count, 2)
        XCTAssertEqual(store.snapshot.agents.map(\.department), ["未分组", "未分组"])
        XCTAssertEqual(store.snapshot.agents.map(\.voice.provider), ["system", "system"])
        XCTAssertEqual(store.snapshot.agents.map(\.chime), ["bell", "wood"])
        XCTAssertEqual(store.snapshot.version, InboxPersistence.version)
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
        XCTAssertEqual(store.snapshot.queue.map(\.voice.voiceID), ["stub-same-id", "stub-same-id"], "queued jobs keep the voice they were queued with")
        XCTAssertTrue(store.snapshot.queue.allSatisfy { $0.catalogVoice == nil })
        let reopened = try InboxStore(url: url)
        XCTAssertEqual(reopened.snapshot.agents[0].voice.voiceID, "system-a")
        XCTAssertNil(reopened.snapshot.agents[0].catalogVoice)
        XCTAssertEqual(reopened.snapshot.agents[1].catalogVoice?.voiceID, "edge-b")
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
