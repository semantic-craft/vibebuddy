import XCTest
@testable import SonoriCore

@MainActor final class ProgressCueTests: XCTestCase {
    func testRulesAreCaseInsensitiveAndBlankKeywordsNeverMatch() {
        var rule = MilestoneRule(); rule.keywords = ["  ", "Delivered", "验收通过"]
        for text in ["★ ready", "[里程碑]完成", "MILESTONE: ready", "delivered", "已经验收通过"] {
            XCTAssertEqual(rule.tier(for: text), .milestone)
        }
        XCTAssertEqual(rule.tier(for: "ordinary report"), .cue)
        rule.alwaysRead = true
        XCTAssertEqual(rule.tier(for: "ordinary report"), .milestone)
    }
    func testDepartmentAssignmentsSurviveRestartAndMove() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("inbox.json"), store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        for i in 0..<12 {
            var agent = AgentProfile(id: .init(source: "fixture", accountScope: "local", stableAgentID: String(i)), name: "Same", voice: .init(voiceID: "fixture", language: "en"))
            agent.department = i < 10 ? "A" : "B"; try store.save(agent)
        }
        XCTAssertEqual(Set(store.snapshot.agents.prefix(10).map(\.chime)).count, 10)
        XCTAssertEqual(Set(store.snapshot.agents.suffix(2).map(\.chime)).count, 2)
        let restored = try InboxStore(url: url)
        XCTAssertEqual(restored.snapshot.agents.map(\.chime), store.snapshot.agents.map(\.chime))
        try restored.moveAgent(restored.snapshot.agents[0].id, to: "B")
        XCTAssertEqual(Set(restored.snapshot.agents.filter { $0.department == "B" }.map(\.chime)).count, 3)
    }
    func testAutomaticTierAndManualReplayFreezeSettings() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        var agent = AgentProfile(id: .init(source: "fixture", accountScope: "local", stableAgentID: "a"), name: "Same", voice: .init(voiceID: "fixture", language: "ko-KR"))
        try store.save(agent)
        var reading = ReadingSettings(); reading.summary = true; reading.language = .voice
        try store.update { $0.milestoneReading = reading }
        var ordinary = Report(nativeID: "one", agent: agent.id, text: "done", occurredAt: .now)
        ordinary.requirementContext = String(repeating: "需", count: 2100)
        try store.receive(ordinary, historical: false)
        let job = try XCTUnwrap(store.snapshot.queue.first)
        XCTAssertEqual(job.tier, .cue); XCTAssertEqual(job.reading?.language, .ko)
        XCTAssertEqual(job.requirementContext?.count, 2000)
        agent.milestoneRule.alwaysRead = true; try store.save(agent)
        XCTAssertEqual(store.snapshot.queue.first?.tier, .cue)
        try store.finish(job, state: .played)
        try store.enqueue(ordinary.id)
        XCTAssertEqual(store.snapshot.queue.first?.tier, .milestone)
        XCTAssertEqual(store.snapshot.queue.first?.reading?.summary, false)
        let restored = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        XCTAssertEqual(restored.snapshot.queue.first?.requirementContext?.count, 2000)
    }
    func testBoundedContextDoesNotSplitGraphemesAndOnlySummarySendsIt() throws {
        let context = String(repeating: "👨‍👩‍👧‍👦", count: 2001)
        var service = TextServiceSettings(); service.endpoint = "https://example.invalid/"; service.model = "fixture"
        var reading = ReadingSettings(); reading.summary = true
        let request = try ReportTextService.request(text: "report", reading: reading, service: service, key: "fixture", requirementContext: context)
        let object = try JSONSerialization.jsonObject(with: XCTUnwrap(request.httpBody)) as! [String: Any]
        let messages = object["messages"] as! [[String: String]]
        XCTAssertEqual(messages.count, 2)
        let material = try JSONSerialization.jsonObject(with: Data(try XCTUnwrap(messages.last?["content"]).utf8)) as! [String: String]
        XCTAssertEqual(material["taskContext"], String(context.prefix(2000)))
        XCTAssertEqual(material["finalText"], "report")
        reading.summary = false
        let translate = try ReportTextService.request(text: "report", reading: reading, service: service, key: "fixture", requirementContext: context)
        let translated = try JSONSerialization.jsonObject(with: XCTUnwrap(translate.httpBody)) as! [String: Any]
        let translatedMessages = translated["messages"] as! [[String: String]]
        XCTAssertEqual(translatedMessages.count, 2)
        let translatedMaterial = try JSONSerialization.jsonObject(with: Data(try XCTUnwrap(translatedMessages.last?["content"]).utf8)) as! [String: String]
        XCTAssertNil(translatedMaterial["taskContext"])
        XCTAssertEqual(translatedMaterial["finalText"], "report")
    }
    func testExplicitAgentReadingOverridesGlobalAndUnknownFollowVoiceFailsExplicitly() {
        var agent = AgentProfile(id: .init(source: "fixture", accountScope: "local", stableAgentID: "a"), name: "Same", voice: .init(voiceID: "fixture", language: "fr-FR"))
        let report = Report(nativeID: "one", agent: agent.id, text: "★ report", occurredAt: .now)
        var global = ReadingSettings(); global.summary = true; global.language = .voice
        XCTAssertEqual(SpeechJob(report: report, profile: agent, defaultReading: global).reading?.language, .voice)
        agent.reading = ReadingSettings()
        let explicit = SpeechJob(report: report, profile: agent, defaultReading: global)
        XCTAssertEqual(explicit.reading?.language, .original)
        XCTAssertEqual(explicit.reading?.summary, false)
    }
    func testProviderPresetsBuildCompatibleRequestsWithoutCredentialsOrNetwork() throws {
        for provider in SummaryProvider.allCases where provider != .custom {
            var settings = TextServiceSettings(); settings.provider = provider
            settings.endpoint = provider.endpoint; settings.model = provider.models.first ?? "fixture-deployment"
            let request = try ReportTextService.request(text: "Fixture", reading: ReadingSettings(), service: settings, key: "fixture")
            XCTAssertEqual(request.url?.scheme, "https")
            XCTAssertEqual(request.httpMethod, "POST")
        }
    }
    func testFailedReplayClearsEarlierSummary() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let agent = AgentProfile(id: .init(source: "fixture", accountScope: "local", stableAgentID: "a"), name: "Same", voice: .init(voiceID: "fixture", language: "en"))
        try store.save(agent)
        let report = Report(nativeID: "one", agent: agent.id, text: "★ report", occurredAt: .now)
        try store.receive(report, historical: false)
        let job = try XCTUnwrap(store.snapshot.queue.first)
        var reading = ReadingSettings(); reading.summary = true
        try store.prepared(job, result: ProcessedText(text: "Old summary", settings: reading, model: "fixture"), text: "Old summary")
        try store.prepared(job, result: nil, text: report.text, failure: "Summary failed; original retained")
        XCTAssertNil(store.snapshot.reports.first?.summary)
        XCTAssertNil(store.snapshot.reports.first?.processed)
        XCTAssertEqual(store.snapshot.queue.first?.preparedText, report.text)
    }
    func testCursorKeepsOnlyFirstUserMessage() throws {
        let rows: [[String: Any]] = [
            ["role":"user", "message":["content":[["type":"text", "text":String(repeating: "a", count: 2100)]]]],
            ["role":"user", "message":["content":[["type":"text", "text":"NEVER SEND SECOND"]]]],
            ["role":"assistant", "message":["content":[["type":"text", "text":"★ done"]]]]
        ]
        let data = try rows.reduce(into: Data()) { $0.append(try JSONSerialization.data(withJSONObject: $1)); $0.append(10) }
        let batch = try CursorSource.parse(data, identity: .init(source: "cursor", accountScope: "fixture", stableAgentID: "a"), modifiedAt: .distantPast, now: .now)
        XCTAssertEqual(batch.reports.first?.requirementContext, String(repeating: "a", count: 2000))
    }
}
