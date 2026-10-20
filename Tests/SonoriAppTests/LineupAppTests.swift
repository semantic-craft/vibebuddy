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

extension LineupAppTests {
    /// #244: a row and the drawer say where the voice comes from; #238: the summary names the fields set here.
    func testInheritanceWordingNamesTheSourceAndTheOverriddenFields() {
        let codex = AgentIdentity.platformSpeaker("codex")
        let name: (AgentIdentity) -> String = { _ in "Codex" }
        XCTAssertEqual(InheritanceCopy.voiceChip(source: .own, voice: "Ara", speakerName: name), "Ara")
        XCTAssertEqual(InheritanceCopy.voiceChip(source: .automatic, voice: "Ara", speakerName: name), "自动错开 · Ara")
        XCTAssertEqual(InheritanceCopy.voiceChip(source: .speaker(codex), voice: "Luna", speakerName: name), "跟随 Codex · Luna")
        XCTAssertEqual(InheritanceCopy.voiceChip(source: .platformDefault, voice: "Eve", speakerName: name), "跟随平台默认 · Eve")
        XCTAssertEqual(InheritanceCopy.voiceValue(source: .own, voice: "Ara", speakerName: name), "音色 Ara")
        XCTAssertEqual(InheritanceCopy.currentVoice(source: .speaker(codex), voice: "Luna", speakerName: name), "Luna（跟随 Codex）")
        XCTAssertEqual(InheritanceCopy.settingSummary(fields: [], platformName: "Codex"), "跟随 Codex 默认")
        XCTAssertEqual(InheritanceCopy.settingSummary(fields: [.reading], platformName: "Codex"), "单独设置：朗读方式")
        XCTAssertEqual(InheritanceCopy.settingSummary(fields: [.voice, .reading, .rule], platformName: "Codex"), "单独设置：音色、朗读方式、提示规则")
    }
}
