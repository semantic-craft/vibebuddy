import XCTest
import CSQLite
import SonoriCore
@testable import SonoriApp

@MainActor final class MultiSourceAcceptanceTests: XCTestCase {
    let session = "00000000-0000-0000-0000-000000000002"
    func sql(_ url: URL, _ query: String) throws {
        var db: OpaquePointer?
        guard sqlite3_open(url.path, &db) == SQLITE_OK else { throw AntigravitySource.Failure.unreadable }
        defer { sqlite3_close(db) }
        guard sqlite3_exec(db, query, nil, nil, nil) == SQLITE_OK else { throw AntigravitySource.Failure.unsupported }
    }
    func json(_ value: Any, _ url: URL) throws { try JSONSerialization.data(withJSONObject:value).write(to:url, options:.atomic) }
    func base32(_ text: String) -> String {
        let alphabet = Array("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567")
        var result = "", bits = 0, buffer = 0
        for byte in text.utf8 {
            buffer = (buffer << 8) | Int(byte); bits += 8
            while bits >= 5 { bits -= 5; result.append(alphabet[(buffer >> bits) & 31]); buffer &= (1 << bits) - 1 }
        }
        if bits > 0 { result.append(alphabet[(buffer << (5 - bits)) & 31]) }
        return result
    }
    func runLoop(audible: Bool) async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriSynthetic-\(UUID())")
        defer { try? FileManager.default.removeItem(at:root) }
        let db = root.appendingPathComponent("conversations/\(session).db")
        let transcript = root.appendingPathComponent("brain/\(session)/.system_generated/logs/transcript_full.jsonl")
        let receiver = root.appendingPathComponent("inbox")
        for dir in [db.deletingLastPathComponent(),transcript.deletingLastPathComponent(),receiver] { try FileManager.default.createDirectory(at:dir, withIntermediateDirectories:true) }
        try sql(db, "CREATE TABLE trajectory_meta(cascade_id TEXT); INSERT INTO trajectory_meta VALUES('\(session)'); CREATE TABLE steps(idx INTEGER,step_type INTEGER,status INTEGER); INSERT INTO steps VALUES(1,1,3); CREATE TABLE executor_metadata(idx INTEGER,data BLOB); INSERT INTO executor_metadata VALUES(0,X'08041801');")
        try sql(root.appendingPathComponent("conversation_summaries.db"), "CREATE TABLE conversation_summaries(conversation_id TEXT,workspace_uris TEXT,title TEXT,not_fully_idle INTEGER); INSERT INTO conversation_summaries VALUES('\(session)','[]','Synthetic',0);")
        let prefix = "sand.client.slice.account.synthetic"
        let bot = root.appendingPathComponent(base32(prefix + ".transcript.replicas.bot") + ".blob")
        try json(["value":["rows":[["id":"bot","name":"Synthetic","isGroup":false]]]],root.appendingPathComponent(base32(prefix + ".roster.last-roster") + ".blob"))
        let stamp = ISO8601DateFormatter().string(from:.now)
        func write(_ step: Int) throws {
            try sql(db,"UPDATE steps SET idx=\(step); UPDATE executor_metadata SET data=X'0804180\(step)';")
            var line = try JSONSerialization.data(withJSONObject:["step_index":step,"type":"PLANNER_RESPONSE","status":"DONE","content":"Antigravity 模拟回报。", "created_at":stamp]); line.append(10); try line.write(to:transcript)
            try json(["value":["entries":[["id":"bot-\(step)","kind":"send-message","requestId":"fixture","seq":step,"timestampMs":Date().timeIntervalSince1970 * 1000,"message":["type":"text","content":"Bot simulated report."]]]]],bot)
            try json(["envelope":["v":1,"id":"receipt-\(step)","from":"fixture.example","from_agent":"bot","agent":"codex","ts":stamp,"kind":"text","text":"Yobiru 模拟回报。"],"received":["at":stamp,"peer":["node":"fixture.example"],"agent":"codex","agent_status":"known","wake":["effective":"now"]]],receiver.appendingPathComponent("receipt-\(step).json"))
        }
        try write(1)
        let seed = receiver.appendingPathComponent("receipt-1.json")
        let batches = [try AntigravitySource.read(database:db,scope:"fixture"), try BotCacheSource.read(url:bot), try YobiruSource.read(url:seed)]
        let paths = [db,bot,seed]
        let storeURL = root.appendingPathComponent("sonori.json")
        let store = try InboxStore(url:storeURL)
        let primary = try XCTUnwrap(PlaybackController.defaultVoice)
        let alternate = try XCTUnwrap(PlaybackController.voices.first { $0.identifier != primary.voiceID && $0.language == "en-US" })
        for i in batches.indices {
            let voice = i == 1 ? VoiceProfile(voiceID:alternate.identifier,language:alternate.language) : primary
            var profile = AgentProfile(id:batches[i].identity,name:"模拟验收",voice:voice)
            // This acceptance exercises dedicated speech, not M6's ordinary completion chime.
            profile.milestoneRule.alwaysRead = true
            try store.save(profile)
            try store.update { $0.connections.append(SourceConnection(path:paths[i].path,scope:batches[i].identity.accountScope,sessionID:batches[i].identity.stableAgentID,source:batches[i].identity.source)) }
        }
        let model = AppModel(store:store,startMonitoring:false)
        // Migration made one speaker per platform; the speaker now carries voice and rule.
        for session in store.snapshot.agents where session.id.isMergedSession {
            var speaker = try XCTUnwrap(store.snapshot.agents.first { $0.id == session.id.platformSpeakerID })
            speaker.voice = session.voice; speaker.overridesDefaults = true; speaker.milestoneRule.alwaysRead = true
            try store.save(speaker)
        }
        await model.poll()
        XCTAssertEqual(store.snapshot.reports.count,3); XCTAssertTrue(store.snapshot.queue.isEmpty)
        try write(2); await model.poll()
        XCTAssertEqual(store.snapshot.reports.count,6); XCTAssertEqual(store.snapshot.queue.count,3)
        XCTAssertTrue(store.snapshot.queue.allSatisfy { $0.tier == .milestone })
        XCTAssertNotEqual(store.snapshot.queue[0].voice.voiceID,store.snapshot.queue[1].voice.voiceID)
        // Rewrite identical bytes to exercise delivery retry through adapters, not only store.receive.
        for file in [transcript,bot,receiver.appendingPathComponent("receipt-2.json")] { try Data(contentsOf:file).write(to:file,options:.atomic) }
        await model.poll()
        XCTAssertEqual(store.snapshot.reports.count,6); XCTAssertEqual(store.snapshot.queue.count,3)
        let restored = try InboxStore(url:storeURL)
        let restarted = AppModel(store:restored,startMonitoring:false)
        await restarted.poll()
        XCTAssertEqual(restored.snapshot.reports.count,6); XCTAssertEqual(restored.snapshot.queue.count,3); XCTAssertTrue(restored.snapshot.paused)
        if audible {
            restarted.player.togglePause()
            let deadline = Date().addingTimeInterval(60)
            while !restored.snapshot.queue.isEmpty && Date() < deadline { try await Task.sleep(for:.milliseconds(100)) }
            XCTAssertTrue(restored.snapshot.queue.isEmpty)
            let played = restored.snapshot.reports.filter { $0.playback == .played }
            XCTAssertEqual(played.count,3)
            for report in played { XCTAssertFalse(report.isRead); XCTAssertEqual(report.actualVoice,restored.snapshot.agents.first { $0.id == report.agent }?.voice) }
            let actualVoices = Set(played.compactMap { $0.actualVoice?.voiceID }).sorted()
            XCTAssertEqual(actualVoices.count, 2)
            print("SYNTHETIC_SOURCE_AUDIO_OBSERVATION pid=\(ProcessInfo.processInfo.processIdentifier) played=\(played.count) actual_voices=\(actualVoices) user_listening=unverified")
        }
        try write(3)
        let offline = AppModel(store:try InboxStore(url:storeURL),startMonitoring:false)
        await offline.poll()
        XCTAssertEqual(offline.store.snapshot.reports.count,9)
        XCTAssertEqual(offline.store.snapshot.queue.count,audible ? 0 : 3)
        print("SYNTHETIC_SOURCE_LOOP_OBSERVATION sources=antigravity,bot,yobiru reports=\(offline.store.snapshot.reports.count) pending=\(offline.store.snapshot.queue.count) paused=\(offline.store.snapshot.paused)")
    }
    func testRealBotRetryAfterRestart() throws {
        guard let path = ProcessInfo.processInfo.environment["SONORI_BOT_ACCEPTANCE_PATH"] else { throw XCTSkip("Opt-in selected Bot cache re-read") }
        let source = URL(fileURLWithPath:path), original = try Data(contentsOf:source)
        let batch = try BotCacheSource.read(url:source)
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriBotRetry-\(UUID())/inbox.json")
        defer { try? FileManager.default.removeItem(at:url.deletingLastPathComponent()) }
        let store = try InboxStore(url:url)
        try store.save(AgentProfile(id:batch.identity,name:"Read-only retry acceptance",voice:try XCTUnwrap(PlaybackController.defaultVoice)))
        for report in batch.reports { try store.receive(report,historical:true) }
        let restored = try InboxStore(url:url)
        for report in try BotCacheSource.read(url:source).reports { XCTAssertFalse(try restored.receive(report,historical:false)) }
        XCTAssertEqual(restored.snapshot.reports.count,batch.reports.count); XCTAssertTrue(restored.snapshot.queue.isEmpty)
        XCTAssertEqual(original,try Data(contentsOf:source))
        print("REAL_BOT_REPROCESS_PASS reports=\(batch.reports.count) restart=true duplicate_queue=0 source_unchanged=true transport_resend=false")
    }
    func testSyntheticSourceLoops() async throws { try await runLoop(audible:false) }
    func testSyntheticSourcesNativeSpeech() async throws {
        guard ProcessInfo.processInfo.environment["SONORI_SYNTHETIC_AUDIO"] == "1" else { throw XCTSkip("Opt-in synthetic source native audio") }
        try await runLoop(audible:true)
    }
}
