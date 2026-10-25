import XCTest
import SonoriAudio
@testable import SonoriCore

@MainActor final class ReportTextTests: XCTestCase {
    func testMockHTTPProcessingWithoutNetwork() async throws {
        let config = URLSessionConfiguration.ephemeral; config.protocolClasses = [SummaryMockProtocol.self]
        let session = URLSession(configuration:config); defer { session.invalidateAndCancel() }
        var service = TextServiceSettings(); service.endpoint = "https://example.invalid/summary"; service.model = "mock"
        var reading = ReadingSettings(); reading.summary = true; reading.language = .en
        let result = try await ReportTextService(session:session).generate(text:"Synthetic input",reading:reading,service:service,key:"fixture-key",requirementContext:String(repeating:"需", count:2100))
        XCTAssertEqual(result.text,"The simulated report is ready, but real service quality is unverified.")
    }
    /// A styled voice rewords the summary (VibeBuddy parity); translation and storage stay plain.
    func testStyleWordingOnlyInSummaryPromptAndNeverStored() throws {
        var service = TextServiceSettings(); service.endpoint = "https://example.invalid/summary"; service.model = "mock"
        var reading = ReadingSettings(); reading.summary = true; reading.language = .zh
        reading.styleWording = "播报人设：测试"
        func prompt(_ r: ReadingSettings) throws -> String {
            let body = try JSONSerialization.jsonObject(with: ReportTextService.request(text: "x", reading: r, service: service, key: "k").httpBody!) as! [String: Any]
            return ((body["messages"] as! [[String: String]]).first!["content"])!
        }
        XCTAssertTrue(try prompt(reading).contains("播报人设：测试"))
        reading.summary = false
        XCTAssertFalse(try prompt(reading).contains("播报人设"))
        let stored = String(decoding: try JSONEncoder().encode(reading), as: UTF8.self)
        XCTAssertFalse(stored.contains("styleWording"))
        let legacy = try JSONDecoder().decode(VoiceProfile.self, from: Data(#"{"voiceID":"v","language":"zh-CN","rate":0.5,"volume":1}"#.utf8))
        XCTAssertNil(legacy.style)
    }
    /// Qwen 3.8 (China) summary mirrors VibeBuddy: DashScope compatible-mode, qwen3.8-flash, thinking off.
    func testQwen38ChinaRequestMatchesVibeBuddy() throws {
        let provider = SummaryProvider.qwen
        XCTAssertEqual(provider.label, "千问 Qwen 3.8（中国区）")
        XCTAssertEqual(provider.endpoint, "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions")
        XCTAssertEqual(provider.models.first, "qwen3.8-flash")
        XCTAssertEqual(provider.sharedVoiceProvider, "qwen")
        var service = TextServiceSettings(); service.provider = provider; service.endpoint = provider.endpoint; service.model = "qwen3.8-flash"
        var reading = ReadingSettings(); reading.summary = true
        let request = try ReportTextService.request(text: "任务完成。", reading: reading, service: service, key: "fixture-key")
        XCTAssertEqual(request.url?.host, "dashscope.aliyuncs.com")
        XCTAssertEqual(request.value(forHTTPHeaderField: "Authorization"), "Bearer fixture-key")
        let body = try JSONSerialization.jsonObject(with: XCTUnwrap(request.httpBody)) as! [String: Any]
        XCTAssertEqual(body["model"] as? String, "qwen3.8-flash")
        XCTAssertEqual(body["enable_thinking"] as? Bool, false)
        XCTAssertEqual(body["max_tokens"] as? Int, 2400)
        XCTAssertEqual(body["stream"] as? Bool, false)
        // A custom URL never receives provider-specific fields; other providers send none.
        service.endpoint = "https://example.invalid/v1/chat/completions"
        let custom = try JSONSerialization.jsonObject(with: XCTUnwrap(ReportTextService.request(text: "x", reading: reading, service: service, key: "k").httpBody)) as! [String: Any]
        XCTAssertNil(custom["enable_thinking"])
        XCTAssertTrue(SummaryProvider.deepseek.extraBody.isEmpty)
        XCTAssertNil(SummaryProvider.deepseek.sharedVoiceProvider)
    }
    func testQueuedJobKeepsItsReadingAndLegacyDecode() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriReading-\(UUID())")
        defer { try? FileManager.default.removeItem(at:root) }
        let store = try InboxStore(url:root.appendingPathComponent("inbox.json"))
        let identity = AgentIdentity(source:"fixture",accountScope:"local",stableAgentID:"a")
        var profile = AgentProfile(id:identity,name:"Same",voice:VoiceProfile(voiceID:"original",language:"en-US"))
        var reading = ReadingSettings(); reading.summary = true; reading.language = .en; profile.reading = reading
        var service = TextServiceSettings(); service.endpoint = "https://example.invalid/v1/chat/completions"; service.model = "fixture"
        try store.save(profile); try store.update { $0.textService = service }
        let report = Report(nativeID:"one",agent:identity,text:"Original evidence is preserved.",occurredAt:.now)
        try store.receive(report,historical:false)
        let job = try XCTUnwrap(store.snapshot.queue.first)
        profile.voice.voiceID = "changed"; profile.reading?.language = .ja; try store.save(profile)
        let result = ProcessedText(text:"Generated fixture summary.",settings:reading,model:"fixture")
        try store.prepared(job,result:result,text:result.text)
        // A queued job keeps the settings it was queued with; a later speaker edit does not reach it.
        XCTAssertEqual(store.snapshot.queue.first?.reading,reading)
        XCTAssertEqual(store.snapshot.queue.first?.voice.voiceID,"original")
        XCTAssertEqual(store.snapshot.queue.first?.preparedText,result.text)
        XCTAssertEqual(store.snapshot.reports.first?.text,report.text)
        XCTAssertEqual(store.snapshot.reports.first?.summary,result.text)
        let restored = try InboxStore(url:root.appendingPathComponent("inbox.json"))
        XCTAssertEqual(restored.snapshot.textService,service)
        // Old v1 JSON has no reading/text-service/processed properties.
        var object = try JSONSerialization.jsonObject(with:JSONEncoder().encode(restored.snapshot)) as! [String:Any]
        object.removeValue(forKey:"textService")
        object["agents"] = try JSONSerialization.jsonObject(with:JSONEncoder().encode([AgentProfile(id:identity,name:"Legacy",voice:profile.voice)]))
        let legacy = try JSONDecoder().decode(InboxSnapshot.self,from:JSONSerialization.data(withJSONObject:object))
        XCTAssertNil(legacy.textService); XCTAssertNil(legacy.agents[0].reading)
    }
    func testRequestOnlySendsReportAndConfiguredModel() throws {
        var service = TextServiceSettings(); service.endpoint = "https://example.invalid/v1/chat/completions"; service.model = "chosen"
        var reading = ReadingSettings(); reading.summary = true; reading.language = .ja
        let request = try ReportTextService.request(text:"Synthetic report",reading:reading,service:service,key:"fixture-key")
        let body = try JSONSerialization.jsonObject(with:XCTUnwrap(request.httpBody)) as! [String:Any]
        XCTAssertEqual(Set(body.keys),Set(["model","stream","messages"]))
        let messages = try XCTUnwrap(body["messages"] as? [[String:String]])
        XCTAssertEqual(messages.count,2)
        let material = try JSONSerialization.jsonObject(with: Data(try XCTUnwrap(messages.last?["content"]).utf8)) as! [String: String]
        XCTAssertEqual(material, ["finalText": "Synthetic report"])
        XCTAssertEqual(request.value(forHTTPHeaderField:"Authorization"),"Bearer fixture-key")
        service.endpoint = "http://example.invalid/"
        XCTAssertThrowsError(try service.validatedURL())
        service.endpoint = "https://user:secret@example.invalid/"
        XCTAssertThrowsError(try service.validatedURL())
    }
    func testRejectsTruncationToolsEmptyAndWrongLanguage() throws {
        var reading = ReadingSettings(); reading.summary = true; reading.language = .en
        func response(_ text: String, reason: String = "stop", tool: Bool = false) throws -> Data {
            var message: [String:Any] = ["role":"assistant","content":text]
            if tool { message["tool_calls"] = [["name":"execute"]] }
            return try JSONSerialization.data(withJSONObject:["choices":[["finish_reason":reason,"message":message]]])
        }
        let valid = "The report is available, but its audio quality has not been verified by the user."
        XCTAssertEqual(try ReportTextService.decode(response(valid),reading:reading,model:"fixture").text,valid)
        for data in try [response(valid,reason:"length"),response(""),response(valid,tool:true),response("这是中文摘要，不能冒充英文译文，也不能改变任务尚未完成的事实。")] {
            XCTAssertThrowsError(try ReportTextService.decode(data,reading:reading,model:"fixture"))
        }
        reading.language = .ja
        for text in ["Sonori API 已完成修复，所有测试通过。", "The Sonori API is fixed. All tests passed.", "The API is fixed. テスト", "部署成功。"] {
            XCTAssertThrowsError(try ReportTextService.decode(response(text), reading: reading, model: "fixture")) {
                XCTAssertEqual($0 as? TextProcessingFailure, .languageMismatch)
            }
        }
    }
}

private final class SummaryMockProtocol: URLProtocol, @unchecked Sendable {
    override class func canInit(with request: URLRequest) -> Bool { request.url?.host == "example.invalid" }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        var body = request.httpBody
        if body == nil, let stream = request.httpBodyStream {
            stream.open(); defer { stream.close() }; var data = Data(); var buffer = [UInt8](repeating: 0, count: 4096)
            while stream.hasBytesAvailable { let n = stream.read(&buffer, maxLength: buffer.count); if n <= 0 { break }; data.append(contentsOf: buffer.prefix(n)) }
            body = data
        }
        let object = body.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
        let messages = object?["messages"] as? [[String: String]]
        XCTAssertEqual(messages?.count, 2)
        let material = messages?.last?["content"].flatMap { $0.data(using: .utf8) }.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: String] }
        XCTAssertEqual(material?["taskContext"], String(repeating: "需", count: 2000))
        XCTAssertEqual(material?["finalText"], "Synthetic input")
        let response = HTTPURLResponse(url:request.url!,statusCode:200,httpVersion:"HTTP/1.1",headerFields:["Content-Type":"application/json"])!
        let data = Data(#"{"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"The simulated report is ready, but real service quality is unverified."}}]}"#.utf8)
        client?.urlProtocol(self,didReceive:response,cacheStoragePolicy:.notAllowed)
        client?.urlProtocol(self,didLoad:data); client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
}

/// #142: text requests reuse one session per endpoint and key; a new key gets a new session.
private final class TextSessionCounter: @unchecked Sendable {
    private let lock = NSLock(); private var count = 0
    var created: Int { lock.withLock { count } }
    func make() -> URLSession {
        lock.withLock { count += 1 }
        let config = URLSessionConfiguration.ephemeral; config.protocolClasses = [SummaryMockProtocol.self]
        return URLSession(configuration: config)
    }
}
extension ReportTextTests {
    func testTextRequestsReuseSessionPerKey() async throws {
        let counter = TextSessionCounter()
        let pool = ProviderSessionPool { counter.make() }
        defer { pool.invalidateAll() }
        let service142 = ReportTextService(pool: pool)
        var service = TextServiceSettings(); service.endpoint = "https://example.invalid/summary"; service.model = "mock-142"
        var reading = ReadingSettings(); reading.summary = true; reading.language = .en
        let context = String(repeating: "需", count: 2100)
        // Different models bypass the result cache, so both calls really hit the wire.
        for model in ["mock-142-a", "mock-142-b"] {
            service.model = model
            _ = try await service142.generate(text: "Synthetic input", reading: reading, service: service, key: "fixture-key-142", requirementContext: context)
        }
        XCTAssertEqual(counter.created, 1, "same endpoint + same key must reuse one session")
        _ = try await service142.generate(text: "Synthetic input", reading: reading, service: service, key: "fixture-key-142-rotated", requirementContext: context)
        XCTAssertEqual(counter.created, 2, "a rotated key must not reuse the old session")
        XCTAssertEqual(pool.services, ["https://example.invalid"])
    }
}

// #353: a successful HTTP response can still contain Chinese for a Japanese reading.
extension ReportTextTests {
    func testJapaneseSummaryRepairsWrongLanguageWithoutRewritingTheReport() async throws {
        let config = URLSessionConfiguration.ephemeral; config.protocolClasses = [LanguageRepairProtocol.self]
        let session = URLSession(configuration: config); defer { session.invalidateAndCancel() }
        for scenario in ["success", "long", "four-sentences"] {
            var service = TextServiceSettings(); service.endpoint = "https://repair.invalid/" + scenario; service.model = "fixture-353"
            var reading = ReadingSettings(); reading.summary = true; reading.language = .ja
            reading.styleWording = "播报人设：热情直接，叫人亲爱的。"
            let result = try await ReportTextService(session: session).generate(text: "修复已安装，尚未确认听感。", reading: reading, service: service, key: "fixture", requirementContext: "核对安装，不得把未听过说成已验收。")
            XCTAssertEqual(result.text, "修正をインストールしました。聞こえ方はまだ確認していません。")
            XCTAssertEqual(result.settings, reading)
            // The prepared result must also pass the playback language gate.
            XCTAssertTrue(TextLanguageCheck.accepts(result.text, language: .ja))
        }
    }
    func testJapaneseLanguageRepairStillRejectsWrongLanguageAndOversizedOutput() async throws {
        for scenario in ["wrong", "oversized", "tools", "four-again"] {
            let config = URLSessionConfiguration.ephemeral; config.protocolClasses = [LanguageRepairProtocol.self]
            let session = URLSession(configuration: config); defer { session.invalidateAndCancel() }
            var service = TextServiceSettings(); service.endpoint = "https://repair.invalid/" + scenario; service.model = "fixture-353"
            var reading = ReadingSettings(); reading.summary = true; reading.language = .ja
            do {
                _ = try await ReportTextService(session: session).generate(text: "修复已安装，尚未确认听感。", reading: reading, service: service, key: "fixture")
                XCTFail("Invalid repair must never become spoken text")
            } catch {
                XCTAssertEqual(error as? TextProcessingFailure, scenario == "wrong" ? .languageMismatch : .invalidOutput)
            }
        }
    }
}
private final class LanguageRepairProtocol: URLProtocol, @unchecked Sendable {
    override class func canInit(with request: URLRequest) -> Bool { request.url?.host == "repair.invalid" }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        do {
            var body = request.httpBody ?? Data()
            if let stream = request.httpBodyStream {
                stream.open(); defer { stream.close() }
                var bytes = [UInt8](repeating: 0, count: 4096)
                while stream.hasBytesAvailable { let n = stream.read(&bytes, maxLength: bytes.count); if n <= 0 { break }; body.append(contentsOf: bytes.prefix(n)) }
            }
            let root = try JSONSerialization.jsonObject(with: body) as! [String: Any]
            let messages = root["messages"] as! [[String: String]]
            let material = try JSONSerialization.jsonObject(with: Data(messages.last!["content"]!.utf8)) as! [String: String]
            let firstOutput = request.url!.lastPathComponent == "long"
                ? String(repeating: "聞こえ方はまだ確認していません。", count: 40)
                : "亲爱的，修复已经安装，听感还没有确认。"
            let initialOutput = request.url!.lastPathComponent == "four-sentences"
                ? "修正をインストールしました。テストは通りました。聞こえ方は未確認です。確認をお願いします。" : firstOutput
            let repair = material["finalText"] == initialOutput
            if repair {
                XCTAssertEqual(material, ["finalText": initialOutput], "Translate the bounded summary, without source history or task context")
                XCTAssertFalse(messages.first!["content"]!.contains("播报人设"))
            } else {
                XCTAssertEqual(material["finalText"], "修复已安装，尚未确认听感。", "An invalid repair must not cause a third request")
            }
            var text = initialOutput
            if repair {
                switch request.url!.lastPathComponent {
                case "four-again": text = "同期を修正しました。テストは通りました。実機では未確認です。待ち時間を選んでください。"
                case "wrong": text = "修复已经安装，但尚未确认听感。"
                case "oversized": text = String(repeating: "聞こえ方はまだ確認していません。", count: 40)
                default: text = "修正をインストールしました。聞こえ方はまだ確認していません。"
                }
            }
            var message: [String: Any] = ["role": "assistant", "content": text]
            if repair && request.url!.lastPathComponent == "tools" { message["tool_calls"] = [["name": "execute"]] }
            let data = try JSONSerialization.data(withJSONObject: ["choices": [["finish_reason": "stop", "message": message]]])
            client?.urlProtocol(self, didReceive: HTTPURLResponse(url: request.url!, statusCode: 200, httpVersion: nil, headerFields: nil)!, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: data); client?.urlProtocolDidFinishLoading(self)
        } catch { client?.urlProtocol(self, didFailWithError: error) }
    }
    override func stopLoading() {}
}
