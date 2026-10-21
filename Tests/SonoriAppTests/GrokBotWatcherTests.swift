import XCTest
@testable import SonoriApp
@testable import SonoriCore

/// Grok Bot client cache shapes as written by Grok Bot 0.72.1 (field names only; no user data).
@MainActor final class GrokBotWatcherTests: XCTestCase {
    private let account = "sand.client.slice.account.fixture-user"
    private func temporary() throws -> URL {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriGrokBot-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: root) }
        return root
    }
    private func write(_ value: [String: Any], _ blob: GrokBotCache.Blob, in directory: URL) throws {
        let data = try JSONSerialization.data(withJSONObject: ["schemaVersion": 1, "value": value])
        try data.write(to: directory.appendingPathComponent(GrokBotCache.filename(blob)))
    }
    private func roster(_ directory: URL) throws {
        try write(["rows": [["id": "bot-turing", "name": "图灵", "isGroup": false],
                            ["id": "bot-plato", "name": "柏拉图", "isGroup": false],
                            ["id": "group-1", "name": "读书会", "isGroup": true]]], .roster(account: account), in: directory)
    }
    private func prompt(_ id: String, seq: Int, at ms: Double, _ text: String, fromAgent: Bool = false) -> [String: Any] {
        var row: [String: Any] = ["kind": "message", "id": id, "role": "user", "content": text, "isStreaming": false,
                                  "timestampMs": ms, "requestId": "r-\(id)", "seq": seq]
        if fromAgent { row["fromAgent"] = ["id": "bot-plato", "name": "柏拉图"] }
        return row
    }
    private func reply(_ id: String, seq: Int, at ms: Double, _ text: String) -> [String: Any] {
        ["kind": "send-message", "id": id, "message": ["type": "text", "content": text], "timestampMs": ms, "requestId": "r", "seq": seq]
    }

    func testEachBotSpeaksNewRepliesInItsOwnVoiceWithoutStoringThem() async throws {
        let root = try temporary()
        let cache = GrokBotCache.directory(home: root)
        try FileManager.default.createDirectory(at: cache, withIntermediateDirectories: true)
        let state = root.appendingPathComponent("state.json")
        let store = try InboxStore(url: state)
        try store.update { $0.automatic = true }
        let model = AppModel(store: store, housekeeping: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()),
                             sourceRoots: SourceRoots(home: root, localScope: "local:fixture"))
        XCTAssertNil(model.grokBotWatcher, "off until the user opts in")
        model.setPlatformEnabled(GrokBotCache.source, true)
        XCTAssertNotNil(model.grokBotWatcher)

        let since = Date()
        let before = (since.timeIntervalSince1970 - 60) * 1000, after = (since.timeIntervalSince1970 + 1) * 1000
        try roster(cache)
        try write(["entries": [prompt("old-q", seq: 1, at: before, "旧问题"), reply("old-a", seq: 2, at: before, "旧回复"),
                               prompt("q1", seq: 3, at: after, "查一下明天的天气"), reply("a1", seq: 4, at: after + 1, "明天晴，最高二十度。")]],
                  .transcript(account: account, bot: "bot-turing"), in: cache)
        try write(["entries": [prompt("relay", seq: 1, at: after, "图灵让我转告", fromAgent: true), reply("p1", seq: 2, at: after + 2, "已整理好书单。")]],
                  .transcript(account: account, bot: "bot-plato"), in: cache)
        try write(["entries": [reply("g1", seq: 1, at: after, "群里的回复")]], .transcript(account: account, bot: "group-1"), in: cache)

        let watcher = GrokBotWatcher(directory: cache, since: since) { await model.receiveGrokBot($0) }
        await watcher.scan()
        let texts = store.snapshot.reports.map(\.text)
        XCTAssertTrue(texts.contains("明天晴，最高二十度。"))
        XCTAssertTrue(texts.contains("已整理好书单。"))
        XCTAssertFalse(texts.contains("旧回复"), "nothing from before watching began")
        XCTAssertFalse(texts.contains("群里的回复"), "group conversations are not spoken")
        XCTAssertEqual(store.snapshot.reports.filter { $0.agent.stableAgentID == "bot-plato" && $0.phase == .started }.count, 0,
                       "a message relayed from another bot is not the user's prompt")
        let start = try XCTUnwrap(store.snapshot.reports.first { $0.agent.stableAgentID == "bot-turing" && $0.phase == .started })
        XCTAssertEqual(start.requirementContext, "查一下明天的天气")
        // The opening was still waiting when the reply arrived, so only the replies are queued.
        XCTAssertEqual(store.snapshot.queue.map(\.text).sorted(), ["已整理好书单。", "明天晴，最高二十度。"])

        // Each bot is a speaker of its own, voiced apart from the other.
        let speakers = Set(store.snapshot.reports.map { store.speaker(of: $0.agent) })
        XCTAssertEqual(speakers, [.projectSpeaker(GrokBotCache.source, project: "bot:bot-turing"), .projectSpeaker(GrokBotCache.source, project: "bot:bot-plato")])
        XCTAssertEqual(store.snapshot.agents.first { $0.id == .projectSpeaker(GrokBotCache.source, project: "bot:bot-turing") }?.name, "Grok Bot · 图灵")

        // An unchanged file is not spoken twice; an appended reply is.
        await watcher.scan()
        XCTAssertEqual(store.snapshot.queue.count, 2)
        try write(["entries": [prompt("q1", seq: 3, at: after, "查一下明天的天气"), reply("a1", seq: 4, at: after + 1, "明天晴，最高二十度。"),
                               reply("a2", seq: 5, at: after + 3, "后天有雨。")]], .transcript(account: account, bot: "bot-turing"), in: cache)
        try FileManager.default.setAttributes([.modificationDate: Date().addingTimeInterval(5)],
                                              ofItemAtPath: cache.appendingPathComponent(GrokBotCache.filename(.transcript(account: account, bot: "bot-turing"))).path)
        await watcher.scan()
        XCTAssertEqual(store.snapshot.reports.filter { $0.text == "后天有雨。" }.count, 1)
        XCTAssertEqual(store.snapshot.reports.filter { $0.text == "明天晴，最高二十度。" }.count, 1)

        // Replies live in memory only: the saved state holds the speakers, not what they said.
        store.flush()
        let saved = try String(contentsOf: state, encoding: .utf8)
        XCTAssertTrue(saved.contains("bot:bot-turing"))
        XCTAssertFalse(saved.contains("后天有雨"))

        model.setPlatformEnabled(GrokBotCache.source, false)
        XCTAssertNil(model.grokBotWatcher)
    }
}
