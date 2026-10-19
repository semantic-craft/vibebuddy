import XCTest
@testable import SonoriCore

final class SourceDiscoveryTests: XCTestCase {
    func write(_ text: String, _ url: URL) throws {
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url)
    }
    func testOnlyApprovedRootsAndNewestStableCandidate() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("Discovery-\(UUID())")
        defer { try? FileManager.default.removeItem(at: home) }
        let roots = SourceRoots(home: home, localScope: "fixture")
        let old = roots.directory(.codex).appendingPathComponent("2026/old.jsonl")
        let latest = roots.directory(.codex).appendingPathComponent("2026/new.jsonl")
        let header = "{\"type\":\"session_meta\",\"payload\":{\"id\":\"session\"}}\n"
        try write(header + "not-read-as-report", old); try write(header, latest)
        try FileManager.default.setAttributes([.modificationDate: Date(timeIntervalSince1970: 1)], ofItemAtPath: old.path)
        let ag = UUID().uuidString
        try write("discovery does not open sqlite", roots.directory(.antigravity).appendingPathComponent("\(ag).db"))
        let cursor = UUID().uuidString
        try write("discovery does not open transcript", roots.directory(.cursor).appendingPathComponent("workspace/agent-transcripts/\(cursor)/\(cursor).jsonl"))
        try write(header, home.appendingPathComponent(".cursor/chats/hidden.jsonl"))
        try write(header, home.appendingPathComponent(".codex/auth.json"))
        try FileManager.default.createSymbolicLink(at: roots.directory(.codex).appendingPathComponent("linked.jsonl"), withDestinationURL: home.appendingPathComponent(".codex/auth.json"))
        var prefs = SourcePreferences()
        XCTAssertEqual(Set(SourceDiscovery.scan(roots: roots, preferences: prefs).candidates.map { $0.identity.source }), ["codex", "antigravity", "cursor"])
        prefs.autoReceive = ["codex": false, "antigravity": false, "cursor": false]
        XCTAssertTrue(SourceDiscovery.scan(roots: roots, preferences: prefs).candidates.isEmpty)
        prefs.automaticDiscovery = true
        let result = SourceDiscovery.scan(roots: roots, preferences: prefs)
        XCTAssertEqual(Set(result.candidates.map { $0.identity.source }), ["codex", "antigravity", "cursor"])
        XCTAssertEqual(result.candidates.filter { $0.identity.source == "codex" }.map { $0.url.resolvingSymlinksInPath() }, [latest.resolvingSymlinksInPath()])
        prefs.disabledSources = [.codex, .cursor]
        XCTAssertEqual(SourceDiscovery.scan(roots: roots, preferences: prefs).candidates.map { $0.identity.source }, ["antigravity"])
    }
    /// More transcripts than the old 1024-entry cache held: a rescan must not reopen any
    /// header it already identified. Unreadable files make a reopen visible as a skip.
    func testRescanOfManyTranscriptsDoesNotReopenKnownHeaders() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("ManyDiscovery-\(UUID())")
        let roots = SourceRoots(home: home, localScope: "fixture")
        let files = (0..<1100).map { roots.directory(.codex).appendingPathComponent("2026/10/19/rollout-\($0).jsonl") }
        defer {
            for file in files { try? FileManager.default.setAttributes([.posixPermissions: 0o644], ofItemAtPath: file.path) }
            try? FileManager.default.removeItem(at: home)
        }
        for (index, file) in files.enumerated() {
            try write("{\"type\":\"session_meta\",\"payload\":{\"id\":\"session-\(index)\"}}\n", file)
        }
        var prefs = SourcePreferences(); prefs.automaticDiscovery = true
        XCTAssertEqual(SourceDiscovery.scan(roots: roots, preferences: prefs).candidates.count, files.count)
        for file in files { try FileManager.default.setAttributes([.posixPermissions: 0], ofItemAtPath: file.path) }
        let rescan = SourceDiscovery.scan(roots: roots, preferences: prefs)
        XCTAssertEqual(rescan.candidates.count, files.count)
        XCTAssertTrue(rescan.notices.isEmpty, "\(rescan.notices)")
    }
    func testGrokAmbiguityAndPinnedScopeDoNotFollowOtherAccount() throws {
        let helper = BotCacheSourceTests()
        let a = try helper.fixture(account: "a")
        let b = try helper.fixture(account: "b")
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("GrokDiscovery-\(UUID())")
        defer { for url in [home, a.deletingLastPathComponent(), b.deletingLastPathComponent()] { try? FileManager.default.removeItem(at: url) } }
        let roots = SourceRoots(home: home, localScope: "fixture")
        let directory = roots.directory(.grok)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        for origin in [a, b] {
            for file in try FileManager.default.contentsOfDirectory(at: origin.deletingLastPathComponent(), includingPropertiesForKeys: nil) {
                try FileManager.default.copyItem(at: file, to: directory.appendingPathComponent(file.lastPathComponent))
            }
        }
        var prefs = SourcePreferences(); prefs.automaticDiscovery = true
        let ambiguous = SourceDiscovery.scan(roots: roots, preferences: prefs)
        XCTAssertTrue(ambiguous.candidates.isEmpty); XCTAssertFalse(ambiguous.notices.isEmpty)
        prefs.grokScope = try BotCacheSource.context(a).scope
        let pinned = SourceDiscovery.scan(roots: roots, preferences: prefs)
        XCTAssertEqual(pinned.candidates.count, 1)
        XCTAssertEqual(pinned.candidates.first?.identity.accountScope, prefs.grokScope)
        try FileManager.default.removeItem(at: directory.appendingPathComponent(a.lastPathComponent))
        XCTAssertEqual(SourceDiscovery.scan(roots: roots, preferences: prefs).candidates.map(\.identity.accountScope), [prefs.grokScope!], "Pinned roster remains selectable while transcript is absent")
    }
    func testIncompleteOtherAccountStillMakesDiscoveryAmbiguousAndRosterListsMissingBots() throws {
        let helper = BotCacheSourceTests()
        let a = try helper.fixture(account: "a")
        let b = try helper.fixture(account: "b")
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("GrokPartial-\(UUID())")
        defer { for url in [home, a.deletingLastPathComponent(), b.deletingLastPathComponent()] { try? FileManager.default.removeItem(at: url) } }
        let roots = SourceRoots(home: home, localScope: "fixture")
        let directory = roots.directory(.grok)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        for file in try FileManager.default.contentsOfDirectory(at: a.deletingLastPathComponent(), includingPropertiesForKeys: nil) {
            try FileManager.default.copyItem(at: file, to: directory.appendingPathComponent(file.lastPathComponent))
        }
        // B has a transcript but no roster: it must still count as a second account.
        try FileManager.default.copyItem(at: b, to: directory.appendingPathComponent(b.lastPathComponent))
        var prefs = SourcePreferences(); prefs.automaticDiscovery = true
        let ambiguous = SourceDiscovery.scan(roots: roots, preferences: prefs)
        XCTAssertTrue(ambiguous.candidates.isEmpty); XCTAssertFalse(ambiguous.notices.isEmpty)
        let copiedA = directory.appendingPathComponent(a.lastPathComponent)
        let roster = try BotCacheSource.context(copiedA).roster
        try helper.write(["rows": [["id": "bot-a", "isGroup": false], ["id": "not-yet-written", "isGroup": false], ["id": "group", "isGroup": true]]], to: roster)
        prefs.grokScope = try BotCacheSource.contextScope(a)
        let alternateA = directory.appendingPathComponent(copiedA.deletingPathExtension().lastPathComponent.lowercased() + "=.blob")
        try FileManager.default.moveItem(at: copiedA, to: alternateA)
        let result = SourceDiscovery.scan(roots: roots, preferences: prefs)
        XCTAssertEqual(result.candidates.first { $0.identity.stableAgentID == "bot-a" }?.url.resolvingSymlinksInPath(), alternateA.resolvingSymlinksInPath())
        XCTAssertEqual(Set(result.candidates.map(\.identity.stableAgentID)), ["bot-a", "not-yet-written"])
        XCTAssertTrue(result.candidates.allSatisfy { $0.identity.accountScope == prefs.grokScope })
        let absent = try XCTUnwrap(result.candidates.first { $0.identity.stableAgentID == "not-yet-written" })
        XCTAssertFalse(FileManager.default.fileExists(atPath: absent.url.path))
        XCTAssertTrue(try BotCacheSource.read(url: absent.url, expectedIdentity: absent.identity, allowMissingTranscript: true).reports.isEmpty)
        XCTAssertThrowsError(try BotCacheSource.read(url: absent.url, expectedIdentity: absent.identity))
        try FileManager.default.removeItem(at: alternateA)
        XCTAssertEqual(SourceDiscovery.scan(roots: roots, preferences: prefs).candidates.count, 2, "Roster-only accounts still expose their direct bots")
    }
    func testOldSnapshotDefaultsAndPreferencesRoundTrip() throws {
        var snapshot = InboxSnapshot()
        XCTAssertNil(snapshot.sourcePreferences)
        var prefs = SourcePreferences(); prefs.automaticDiscovery = true; prefs.disabledSources = [.cursor]; prefs.grokScope = "scope-a"
        snapshot.sourcePreferences = prefs
        XCTAssertEqual(try JSONDecoder().decode(InboxSnapshot.self, from: JSONEncoder().encode(snapshot)).sourcePreferences, prefs)
    }
}
