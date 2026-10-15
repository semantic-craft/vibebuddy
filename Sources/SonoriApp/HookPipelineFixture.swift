import Foundation
import SonoriCore
import SonoriAudio

/// Explicit isolated QA only: real reception/queue/preparation/playback transitions,
/// synthetic model HTTP response and silent audio sink; never real model/audio evidence.
@MainActor enum HookPipelineFixture {
    static var enabled: Bool {
        let args = ProcessInfo.processInfo.arguments
        return ["--ui-smoke-test", "--hook-preview", "--hook-pipeline-fixture"].allSatisfy(args.contains)
    }
    static func player(store: InboxStore) -> PlaybackController {
        let keys = MemoryVoiceCredentials()
        try? keys.save("fixture-only", for: .gemini)
        let services = VoiceServices(credentials: keys, makeSynthesizer: { _ in FixtureSpeech() })
        let configuration = URLSessionConfiguration.ephemeral
        configuration.protocolClasses = [FixtureTextProtocol.self]
        let text = ReportTextService(session: URLSession(configuration: configuration))
        return PlaybackController(store: store, services: services, makeAudioPlayer: { _ in FixtureAudio() },
            processText: { body, reading, service, context in
                try await text.generate(text: body, reading: reading, service: service, key: "fixture-only", requirementContext: context)
            })
    }
}
private struct FixtureSpeech: SpeechSynthesizer {
    func synthesize(_ text: String, apiKey: String) async throws -> Data { Data([1]) }
}
@MainActor private final class FixtureAudio: SpeechAudioPlayer {
    var onCompletion: ((Bool) -> Void)?
    var volume: Float = 1
    var rate: Float = 1
    private var task: Task<Void, Never>?
    var isPlaying = false
    func play() -> Bool {
        isPlaying = true
        task = Task { @MainActor in
            do { try await Task.sleep(for: .milliseconds(80)) } catch { return }
            isPlaying = false; onCompletion?(true)
        }
        return true
    }
    func pause() { task?.cancel(); isPlaying = false }
    func stop() { pause() }

}
private final class FixtureTextProtocol: URLProtocol, @unchecked Sendable {
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        guard request.url?.host == "example.invalid" else { client?.urlProtocol(self, didFailWithError: URLError(.unsupportedURL)); return }
        let body = Data(#"{"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"合成の完了報告を受信しました。これはローカルの検証結果です。実際のモデルと音声は未検証です。"}}]}"#.utf8)
        client?.urlProtocol(self, didReceive: HTTPURLResponse(url: request.url!, statusCode: 200, httpVersion: nil, headerFields: ["Content-Type":"application/json"])!, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: body); client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
}
