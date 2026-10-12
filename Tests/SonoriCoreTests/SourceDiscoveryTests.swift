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
        XCTAssertTrue(SourceDiscovery.scan(roots: roots, preferences: prefs).candidates.isEmpty)
        prefs.automaticDiscovery = true
        let result = SourceDiscovery.scan(roots: roots, preferences: prefs)
        XCTAssertEqual(Set(result.candidates.map { $0.identity.source }), ["codex", "antigravity", "cursor"])
        XCTAssertEqual(result.candidates.filter { $0.identity.source == "codex" }.map { $0.url.resolvingSymlinksInPath() }, [latest.resolvingSymlinksInPath()])
        prefs.disabledSources = [.codex, .cursor]
        XCTAssertEqual(SourceDiscovery.scan(roots: roots, preferences: prefs).candidates.map { $0.identity.source }, ["antigravity"])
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
        XCTAssertTrue(SourceDiscovery.scan(roots: roots, preferences: prefs).candidates.isEmpty)
    }
    func testOldSnapshotDefaultsAndPreferencesRoundTrip() throws {
        var snapshot = InboxSnapshot()
        XCTAssertNil(snapshot.sourcePreferences)
        var prefs = SourcePreferences(); prefs.automaticDiscovery = true; prefs.disabledSources = [.cursor]; prefs.grokScope = "scope-a"
        snapshot.sourcePreferences = prefs
        XCTAssertEqual(try JSONDecoder().decode(InboxSnapshot.self, from: JSONEncoder().encode(snapshot)).sourcePreferences, prefs)
    }
}
