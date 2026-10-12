import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class LineupAppTests: XCTestCase {
    func testPendingCatalogVoiceFailsExplicitlyWithoutSystemFallback() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriCatalogPlayback-\(UUID())/inbox.json")
        defer { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        let store = try InboxStore(url: url)
        let profile = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "stub", stableAgentID: "a"), name: "stub", voice: try XCTUnwrap(PlaybackController.defaultVoice))
        try store.save(profile)
        try store.assignVoice(LineupVoice(provider: "edgeTTS", voiceID: "stub-edge", name: "stub", language: "ja-JP"), to: profile.id)
        try store.receive(Report(nativeID: "r", agent: profile.id, text: "stub", occurredAt: .now), historical: false)
        let speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, processText: { _,_,_ in XCTFail("No API calls"); throw TextProcessingFailure.configuration })
        player.togglePause()
        XCTAssertTrue(speech.submitted.isEmpty)
        XCTAssertEqual(store.snapshot.reports[0].playback, .failed)
        XCTAssertTrue(store.snapshot.reports[0].failure?.contains("M3") == true)
        XCTAssertNil(store.snapshot.reports[0].actualVoice)
    }
    func testSystemDirectoryRefreshAndCommitAvailabilityUseLatestSnapshot() throws {
        let old = LineupVoice(provider: "system", voiceID: "old", name: "旧声音", language: "ja-JP")
        let new = LineupVoice(provider: "system", voiceID: "new", name: "新声音", language: "ja-JP")
        let before = LineupCatalog.makeEntries(systemVoices: [old])
        let after = LineupCatalog.makeEntries(systemVoices: [new])
        XCTAssertEqual(before.filter(\.previewable).map(\.binding), [old])
        XCTAssertEqual(after.filter(\.previewable).map(\.binding), [new])
        XCTAssertTrue(LineupCatalog.groups(query: "旧声音", language: "ja", favorites: [], entries: after).isEmpty)
        XCTAssertEqual(LineupCatalog.groups(query: "新声音", language: "ja", favorites: [], entries: after).map(\.1).flatMap { $0 }.map(\.binding), [new])
        XCTAssertThrowsError(try LineupCatalog.ensureAvailable([old], installedIDs: ["new"]))
        XCTAssertNoThrow(try LineupCatalog.ensureAvailable([new], installedIDs: ["new"]))
    }
    func testCatalogIdentitySearchGroupsAndPresetReferences() {
        let entries = LineupCatalog.entries
        XCTAssertEqual(Set(entries.map(\.id)).count, entries.count)
        let groups = LineupCatalog.groups(query: "Nanami", language: "ja", favorites: [])
        XCTAssertTrue(groups.flatMap(\.1).contains { $0.binding.voiceID == "ja-JP-NanamiNeural" })
        let japanese = LineupCatalog.groups(query: "", language: "ja", favorites: []).flatMap(\.1)
        XCTAssertTrue(japanese.contains { $0.binding.provider == "gemini" })
        XCTAssertTrue(japanese.allSatisfy { $0.binding.language.hasPrefix("ja") })
        XCTAssertTrue(LineupCatalog.groups(query: "", language: "ko", favorites: []).isEmpty)
        let favorite = entries[0]
        XCTAssertEqual(LineupCatalog.groups(query: "", language: "★ 收藏", favorites: [favorite.id]).flatMap(\.1).map(\.id), [favorite.id])
        XCTAssertTrue(entries.filter { !$0.selectable }.allSatisfy { !$0.previewable })
    }
}
