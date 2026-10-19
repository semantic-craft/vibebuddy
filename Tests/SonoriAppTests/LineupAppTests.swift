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
    }
    func testCatalogIdentitySearchGroupsAndPresetReferences() {
        let entries = LineupCatalog.makeEntries(systemVoices: [.init(provider: "system", voiceID: "fixture", name: "Fixture", language: "ja-JP")])
        XCTAssertEqual(Set(entries.map(\.id)).count, entries.count)
        let groups = LineupCatalog.groups(query: "Nanami", filter: .japanese, favorites: [], entries: entries)
        XCTAssertTrue(groups.flatMap(\.1).contains { $0.binding.voiceID == "ja-JP-NanamiNeural" })
        let japanese = LineupCatalog.groups(query: "", filter: .japanese, favorites: [], entries: entries).flatMap(\.1)
        XCTAssertTrue(japanese.contains { $0.binding.provider == "gemini" })
        XCTAssertTrue(japanese.allSatisfy { $0.binding.language.hasPrefix("ja") })
        XCTAssertTrue(LineupCatalog.groups(query: "", filter: .korean, favorites: [], entries: entries).flatMap(\.1).contains { $0.binding.voiceID == "ko-KR-SunHiNeural" })
        let favorite = entries[0]
        XCTAssertEqual(LineupCatalog.groups(query: "", filter: .favorites, favorites: [favorite.id], entries: entries).flatMap(\.1).map(\.id), [favorite.id])
        XCTAssertTrue(entries.filter { !$0.selectable }.allSatisfy { !$0.previewable })
    }
    /// Platform defaults used to list multilingual voices only once, under the zh-CN placeholder.
    func testProviderVoicesFilterByLanguageAndBindToIt() {
        let entries = LineupCatalog.makeEntries(systemVoices: [.init(provider: "system", voiceID: "fixture", name: "Fixture", language: "ja-JP")])
        XCTAssertEqual(LineupCatalog.providers(in: entries).first, "system")
        XCTAssertTrue(LineupCatalog.providers(in: entries).contains("openai"))
        XCTAssertEqual(LineupCatalog.languages(of: "system", in: entries), [.japanese])
        XCTAssertTrue(LineupCatalog.languages(of: "openai", in: entries).contains(.english))
        let english = LineupCatalog.voices(of: "openai", language: .english, in: entries)
        XCTAssertTrue(english.contains { $0.binding.voiceID == "alloy" })
        XCTAssertTrue(english.allSatisfy { $0.binding.provider == "openai" && $0.binding.language == "en-US" })
        XCTAssertTrue(LineupCatalog.voices(of: "system", language: .english, in: entries).isEmpty)
    }
}
