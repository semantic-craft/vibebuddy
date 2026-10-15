import Foundation
import Testing
@testable import SonoriAudio

private final class WireState: @unchecked Sendable {
    let lock = NSLock()
    var handler: (@Sendable (URLRequest) throws -> (Int, Data))?
    func set(_ handler: @escaping @Sendable (URLRequest) throws -> (Int, Data)) { lock.withLock { self.handler = handler } }
    func run(_ request: URLRequest) throws -> (Int, Data) {
        let handler = lock.withLock { self.handler! }; return try handler(request)
    }
}
private final class VoiceURLProtocol: URLProtocol, @unchecked Sendable {
    static let state = WireState()
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        do {
            var captured = request
            if captured.httpBody == nil, let stream = request.httpBodyStream {
                stream.open(); defer { stream.close() }
                var bytes = Data(); var buffer = [UInt8](repeating: 0, count: 4096)
                while stream.hasBytesAvailable {
                    let count = stream.read(&buffer, maxLength: buffer.count)
                    if count <= 0 { break }; bytes.append(contentsOf: buffer.prefix(count))
                }
                captured.httpBody = bytes
            }
            let (status, data) = try Self.state.run(captured)
            client?.urlProtocol(self, didReceive: HTTPURLResponse(url: request.url!, statusCode: status, httpVersion: nil, headerFields: nil)!, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: data); client?.urlProtocolDidFinishLoading(self)
        } catch { client?.urlProtocol(self, didFailWithError: error) }
    }
    override func stopLoading() {}
    static func session() -> URLSession {
        let config = URLSessionConfiguration.ephemeral; config.protocolClasses = [Self.self]
        return URLSession(configuration: config)
    }
}
private actor StubQwenSocket: QwenSpeechSocket {
    var id = ""
    var received = 0
    var actions: [String] = []
    nonisolated func resume() {}
    nonisolated func cancel(with closeCode: URLSessionWebSocketTask.CloseCode, reason: Data?) {}
    func send(_ message: URLSessionWebSocketTask.Message) async throws {
        guard case .string(let text) = message else { Issue.record("Expected JSON"); return }
        let root = try JSONSerialization.jsonObject(with: Data(text.utf8)) as! [String: Any]
        let header = root["header"] as! [String: Any]
        id = header["task_id"] as! String
        actions.append(header["action"] as! String)
        if actions.last == "run-task" {
            let payload = root["payload"] as! [String: Any]
            #expect(payload["model"] as? String == QwenSpeechSynthesizer.defaultModel)
            #expect((payload["parameters"] as? [String: Any])?["voice"] as? String == "explicit-voice")
        }
    }
    func receive() async throws -> URLSessionWebSocketTask.Message {
        received += 1
        if received == 2 { return .data(Data([1, 2])) }
        return .string("{\"header\":{\"task_id\":\"\(id)\",\"event\":\"\(received == 1 ? "task-started" : "task-finished")\"}}")
    }
}
@Suite("M3 provider wire contracts", .serialized)
struct ProviderWireTests {
    @Test func httpProvidersUseStubURLProtocol() async throws {
        for provider in [VoiceProvider.openai, .minimax, .doubao, .gemini, .mimo] {
            VoiceURLProtocol.state.set { request in
                #expect(request.httpMethod == "POST")
                let keyHeader = provider == .gemini ? "x-goog-api-key" : provider == .doubao ? "X-Api-Key" : provider == .mimo ? "api-key" : "Authorization"
                #expect(request.value(forHTTPHeaderField: keyHeader) == (keyHeader == "Authorization" ? "Bearer stub-key" : "stub-key"))
                let body = try JSONSerialization.jsonObject(with: request.httpBody ?? Data()) as! [String: Any]
                switch provider {
                case .mimo:
                    #expect(request.url?.host == "api.xiaomimimo.com")
                    #expect(body["model"] as? String == MiMoSpeechSynthesizer.defaultModel)
                    #expect(body["stream"] as? Bool == false)
                    #expect((body["messages"] as? [[String: String]]) == [["role": "assistant", "content": "stub"]])
                    #expect((body["audio"] as? [String: String]) == ["format": "mp3", "voice": "explicit-voice"])
                    return (200, Data("{\"choices\":[{\"finish_reason\":\"stop\",\"message\":{\"audio\":{\"data\":\"AQI=\"}}}]}".utf8))
                case .openai:
                    #expect(request.url?.host == "api.openai.com")
                    #expect(body["voice"] as? String == "explicit-voice")
                    return (200, Data([1, 2]))
                case .minimax:
                    #expect(request.url?.host == "api.minimax.cn")
                    #expect((body["voice_setting"] as? [String: Any])?["voice_id"] as? String == "explicit-voice")
                    return (200, Data("{\"base_resp\":{\"status_code\":0},\"data\":{\"status\":2,\"audio\":\"0102\"}}".utf8))
                case .doubao:
                    #expect(request.url?.host == "openspeech.bytedance.com")
                    #expect((body["req_params"] as? [String: Any])?["speaker"] as? String == "explicit-voice")
                    return (200, Data("{\"code\":0,\"data\":\"AQI=\"}\n{\"code\":20000000}".utf8))
                case .gemini:
                    #expect(request.url?.host == "generativelanguage.googleapis.com")
                    #expect(body["store"] as? Bool == false)
                    let wav = SpeechSynthesisHTTP.wav(pcm16: Data([0, 0]), sampleRate: 24000)
                    return (200, try JSONSerialization.data(withJSONObject: ["status": "completed", "steps": [["type": "model_output", "content": [["type": "audio", "mime_type": "audio/wav", "data": wav.base64EncodedString()]]]]]))
                default: throw SpeechSynthesisFailure.configuration
                }
            }
            try await SpeechSynthesisHTTP.$sessionOverride.withValue(VoiceURLProtocol.session) { () async throws -> Void in
                let config = SpeechSynthesisConfiguration(provider: provider, model: SpeechSynthesis.support(provider)!.defaultModel, voice: "explicit-voice")
                #expect(!(try await SpeechSynthesis.synthesizer(config)!.synthesize("stub", apiKey: "stub-key")).isEmpty)
                for (code, failure) in [(401, SpeechSynthesisFailure.rejected), (402, provider == .gemini ? .transport : .quotaExceeded), (429, .rateLimited)] {
                    VoiceURLProtocol.state.set { _ in (code, Data("never echo response".utf8)) }
                    await #expect(throws: failure) { try await SpeechSynthesis.synthesizer(config)!.synthesize("stub", apiKey: "stub-key") }
                }
            }
        }
    }
    @Test func edgeUsesNoCredentialAndSSMLThroughStubHTTP() async throws {
        VoiceURLProtocol.state.set { request in
            #expect(request.value(forHTTPHeaderField: "Authorization") == "stub-endpoint-token")
            #expect(String(data: request.httpBody ?? Data(), encoding: .utf8)?.contains("ja-JP-NanamiNeural") == true)
            return (200, Data([1, 2]))
        }
        let tokens = EdgeTTSTokenStore { .init(region: "stub", token: "stub-endpoint-token", expiresAt: .distantFuture) }
        try await SpeechSynthesisHTTP.$sessionOverride.withValue(VoiceURLProtocol.session) { () async throws -> Void in
            let synth = EdgeTTSSpeechSynthesizer(voice: "ja-JP-NanamiNeural", tokenStore: tokens)
            #expect(try await synth.synthesize("テスト", apiKey: "") == Data([1, 2]))
        }
    }
    @Test func qwenWebSocketFramesAndInternationalRoute() async throws {
        let socket = StubQwenSocket()
        try await QwenSpeechTransport.$socketOverride.withValue({ request in
            #expect(request.url?.host?.contains("intl") == true)
            #expect(request.value(forHTTPHeaderField: "Authorization") == "Bearer stub-key")
            return socket
        }) { () async throws -> Void in
            let config = SpeechSynthesisConfiguration(provider: .qwen, model: QwenSpeechSynthesizer.defaultModel, voice: "explicit-voice", qwenUseIntl: true)
            #expect(try await SpeechSynthesis.synthesizer(config)!.synthesize("stub", apiKey: "stub-key") == Data([1, 2]))
            #expect(await socket.actions == ["run-task", "continue-task", "finish-task"])
        }
    }
}

extension ProviderWireTests {
    @Test func requestsAndVoices() async throws {
        try await SpeechSynthesisHTTP.$sessionOverride.withValue(VoiceURLProtocol.session) {
            VoiceURLProtocol.state.set { request in
                #expect(request.url?.absoluteString == "https://api.x.ai/v1/tts")
                #expect(request.httpMethod == "POST")
                #expect(request.value(forHTTPHeaderField: "Authorization") == "Bearer stub-key")
                #expect(request.value(forHTTPHeaderField: "Content-Type") == "application/json")
                let body = try JSONSerialization.jsonObject(with: request.httpBody!) as! [String: String]
                #expect(body == ["text": "한국어 테스트", "voice_id": "rex", "language": "ko"])
                return (200, Data([1, 2]))
            }
            #expect(try await GrokSpeechSynthesizer(voice: "rex", language: .korean).synthesize("한국어 테스트", apiKey: "stub-key") == Data([1, 2]))
            VoiceURLProtocol.state.set { request in
                #expect(request.url?.absoluteString == "https://api.x.ai/v1/tts")
                let body = try JSONSerialization.jsonObject(with: request.httpBody!) as! [String: String]
                #expect(body == ["text": "日本語の音声です。", "voice_id": "ara", "language": "ja"])
                return (200, Data([1, 2]))
            }
            #expect(try await GrokSpeechSynthesizer(voice: "ara", language: .japanese).synthesize("日本語の音声です。", apiKey: "stub-key") == Data([1, 2]))
            VoiceURLProtocol.state.set { request in
                #expect(request.url?.absoluteString == "https://api.x.ai/v1/tts/voices")
                #expect(request.httpMethod == "GET")
                #expect(request.value(forHTTPHeaderField: "Authorization") == "Bearer stub-key")
                return (200, Data(#"{"voices":[{"voice_id":"eve","name":"Eve","language":"multilingual"}]}"#.utf8))
            }
            let voices = try await GrokSpeechSynthesizer.voices(apiKey: "stub-key")
            #expect(voices.count == 1)
            #expect(voices.first?.voiceID == "eve")
            #expect(voices.first?.language == "multilingual")
            VoiceURLProtocol.state.set { _ in
                (200, Data(#"{"voices":[{"voice_id":"helix","name":"Helix"}]}"#.utf8))
            }
            let multilingualVoices = try await GrokSpeechSynthesizer.voices(apiKey: "stub-key")
            #expect(multilingualVoices.first?.voiceID == "helix")
            for (status, failure) in [(401, SpeechSynthesisFailure.rejected), (402, .quotaExceeded), (404, .configuration), (429, .rateLimited), (500, .transport), (503, .transport)] {
                VoiceURLProtocol.state.set { _ in (status, Data("redacted".utf8)) }
                await #expect(throws: failure) { try await GrokSpeechSynthesizer().synthesize("test", apiKey: "stub-key") }
                await #expect(throws: failure) { try await GrokSpeechSynthesizer.voices(apiKey: "stub-key") }
            }
            VoiceURLProtocol.state.set { _ in (200, Data(#"{"voices":[{"name":"Broken"}]}"#.utf8)) }
            await #expect(throws: SpeechSynthesisFailure.transport) { try await GrokSpeechSynthesizer.voices(apiKey: "stub-key") }
        }
    }
}
