import XCTest
@testable import SonoriCore

@MainActor final class PlatformSpeakerTests: XCTestCase {
    private func store() throws -> InboxStore {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriSpeakers-\(UUID())")
        addTeardownBlock { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        return try InboxStore(url: root.appendingPathComponent("inbox.json"))
    }
    private func id(_ source: String, _ session: String) -> AgentIdentity {
        AgentIdentity(source: source, accountScope: "fixture", stableAgentID: session)
    }

    func testMigrationKeepsSessionsAndCountsOneSpeakerPerPlatform() throws {
        let store = try store()
        for s in ["a", "b", "c"] { try store.save(AgentProfile(id: id("codex", s), name: "Codex \(s)", voice: VoiceProfile(voiceID: "old-\(s)", language: "zh-CN"))) }
        for s in ["bot1", "bot2"] { try store.save(AgentProfile(id: id("grok-bot-cache", s), name: s, voice: store.defaultVoice)) }
        try store.ensurePlatformSpeakers()
        try store.ensurePlatformSpeakers() // idempotent
        let codex = store.snapshot.agents.filter { $0.id.source == "codex" }
        XCTAssertEqual(codex.count, 4, "three sessions kept, plus one speaker")
        XCTAssertEqual(codex.filter { !$0.id.usesPlatformSpeaker }.map(\.id), [.platformSpeaker("codex")], "Codex counts as 1 speaker")
        XCTAssertEqual(store.mergedSessions(of: .platformSpeaker("codex")).map(\.voice.voiceID), ["old-a", "old-b", "old-c"], "session data untouched")
        XCTAssertEqual(store.snapshot.agents.filter { $0.id.source == "grok-bot-cache" && !$0.id.usesPlatformSpeaker }.count, 2, "Grok Bot keeps one speaker per bot")
        XCTAssertFalse(store.snapshot.agents.contains { $0.id == .platformSpeaker("grok-bot-cache") })
    }

    func testSessionsSpeakWithTheirSpeakersVoiceAndStyle() throws {
        let store = try store()
        try store.save(AgentProfile(id: id("cursor", "s1"), name: "S1", voice: store.defaultVoice))
        try store.save(AgentProfile(id: id("grok-bot-cache", "bot1"), name: "Bot", voice: store.defaultVoice))
        try store.ensurePlatformSpeakers()
        let voice = LineupVoice(provider: "qwen", voiceID: "anyuqing_v3.1", name: "安语晴", language: "zh-CN")
        try store.assignVoice(voice, to: id("cursor", "s1")) // routed to the Cursor speaker
        let speaker = try XCTUnwrap(store.snapshot.agents.first { $0.id == .platformSpeaker("cursor") })
        XCTAssertEqual(speaker.voice.voiceID, "anyuqing_v3.1")
        var withStyle = speaker; withStyle.voice.style = "sultry"; try store.save(withStyle)
        let session = try XCTUnwrap(store.snapshot.agents.first { $0.id == id("cursor", "s1") })
        XCTAssertEqual(store.resolvedProfile(session).voice.voiceID, "anyuqing_v3.1")
        XCTAssertEqual(store.resolvedProfile(session).voice.style, "sultry", "style lives on the speaker too")
        XCTAssertEqual(store.resolvedProfile(session).name, "S1")
        // A new session after migration gets the same speaker.
        try store.save(AgentProfile(id: id("cursor", "s2"), name: "S2", voice: store.defaultVoice))
        XCTAssertEqual(store.resolvedProfile(store.snapshot.agents.last { $0.id == id("cursor", "s2") }!).voice.style, "sultry")
        // Grok Bot is per bot.
        try store.assignVoice(voice, to: id("grok-bot-cache", "bot1"))
        XCTAssertEqual(store.snapshot.agents.first { $0.id == id("grok-bot-cache", "bot1") }?.voice.voiceID, "anyuqing_v3.1")
    }
}
