import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class LineupAppTests: XCTestCase {
    func testSystemDirectoryRefreshAndCommitAvailabilityUseLatestSnapshot() throws {
        let old = LineupVoice(provider: "system", voiceID: "old", name: "旧声音", language: "ja-JP")
        let new = LineupVoice(provider: "system", voiceID: "new", name: "新声音", language: "ja-JP")
        let before = LineupCatalog.makeEntries(systemVoices: [old])
        let after = LineupCatalog.makeEntries(systemVoices: [new])
        XCTAssertEqual(before.filter(\.previewable).map(\.binding), [old])
        XCTAssertEqual(after.filter(\.previewable).map(\.binding), [new])
        XCTAssertTrue(LineupCatalog.groups(query: "旧声音", filter: .japanese, favorites: [], entries: after).isEmpty)
        XCTAssertEqual(LineupCatalog.groups(query: "新声音", filter: .japanese, favorites: [], entries: after).map(\.1).flatMap { $0 }.map(\.binding), [new])
        XCTAssertThrowsError(try LineupCatalog.ensureAvailable([old], installedIDs: ["new"]))
        XCTAssertNoThrow(try LineupCatalog.ensureAvailable([new], installedIDs: ["new"]))
    }
    func testCatalogIdentitySearchGroupsAndPresetReferences() {
        let entries = LineupCatalog.entries
        XCTAssertEqual(Set(entries.map(\.id)).count, entries.count)
        let groups = LineupCatalog.groups(query: "Nanami", filter: .japanese, favorites: [])
        XCTAssertTrue(groups.flatMap(\.1).contains { $0.binding.voiceID == "ja-JP-NanamiNeural" })
        let japanese = LineupCatalog.groups(query: "", filter: .japanese, favorites: []).flatMap(\.1)
        XCTAssertTrue(japanese.contains { $0.binding.provider == "gemini" })
        XCTAssertTrue(japanese.allSatisfy { $0.binding.language.hasPrefix("ja") })
        XCTAssertTrue(LineupCatalog.groups(query: "", filter: .korean, favorites: []).flatMap(\.1).contains { $0.binding.voiceID == "ko-KR-SunHiNeural" })
        let favorite = entries[0]
        XCTAssertEqual(LineupCatalog.groups(query: "", filter: .favorites, favorites: [favorite.id]).flatMap(\.1).map(\.id), [favorite.id])
        XCTAssertTrue(entries.filter { !$0.selectable }.allSatisfy { !$0.previewable })
    }
}
