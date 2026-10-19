import Foundation
import Testing
@testable import SonoriAudio

@Suite("Edge TTS Speech Synthesizer")
struct EdgeTTSSpeechSynthesizerTests {
    @Test("Synthesizes audio without requiring apiKey")
    func synthesizesAudioWithoutApiKey() async throws {
        let fakeMp3 = Data([0xFF, 0xF3, 0x64, 0xC4, 0x00, 0x01, 0x02, 0x03])
        let capturedUrl = LockIsolated<URL?>(nil)
        let capturedHeaders = LockIsolated<[String: String]>([:])
        let capturedBody = LockIsolated<Data?>(nil)

        let tokenStore = EdgeTTSTokenStore {
            EdgeTTSTokenStore.EndpointInfo(
                region: "eastus",
                token: "mock-jwt-token",
                expiresAt: Date().addingTimeInterval(3600)
            )
        }

        let synthesizer = EdgeTTSSpeechSynthesizer(
            voice: "zh-CN-XiaoxiaoNeural",
            tokenStore: tokenStore,
            postHandler: { url, headers, body in
                capturedUrl.withValue { $0 = url }
                capturedHeaders.withValue { $0 = headers }
                capturedBody.withValue { $0 = body }
                return fakeMp3
            }
        )

        let result = try await synthesizer.synthesize("你好，Edge TTS！", apiKey: "")

        #expect(result == fakeMp3)
        #expect(capturedUrl.value?.absoluteString == "https://eastus.tts.speech.microsoft.com/cognitiveservices/v1")
        #expect(capturedHeaders.value["Authorization"] == "mock-jwt-token")
        #expect(capturedHeaders.value["Content-Type"] == "application/ssml+xml")
        #expect(capturedHeaders.value["X-Microsoft-OutputFormat"] == "audio-24khz-48kbitrate-mono-mp3")
        let bodyString = capturedBody.value.flatMap { String(data: $0, encoding: .utf8) } ?? ""
        #expect(bodyString.contains("zh-CN-XiaoxiaoNeural"))
        #expect(bodyString.contains("你好，Edge TTS！"))
    }

    @Test("Rejects empty or whitespace-only text with configuration failure")
    func rejectsEmptyText() async {
        let synthesizer = EdgeTTSSpeechSynthesizer()
        await #expect(throws: SpeechSynthesisFailure.configuration) {
            _ = try await synthesizer.synthesize("   ", apiKey: "")
        }
    }

    @Test("A rejected token is refreshed and the request retried once")
    func retriesOnceWithFreshTokenAfterRejection() async throws {
        let tokenFetchCount = LockIsolated(0)
        let tokenStore = EdgeTTSTokenStore {
            tokenFetchCount.withValue { $0 += 1 }
            return EdgeTTSTokenStore.EndpointInfo(region: "eastus", token: "token-\(tokenFetchCount.value)",
                                                  expiresAt: Date().addingTimeInterval(3600))
        }
        let sentTokens = LockIsolated<[String]>([])
        let audio = Data([0xFF, 0xF3])
        let synthesizer = EdgeTTSSpeechSynthesizer(voice: "zh-CN-XiaoxiaoNeural", tokenStore: tokenStore, postHandler: { _, headers, _ in
            let token = headers["Authorization"] ?? ""
            sentTokens.withValue { $0.append(token) }
            if token == "token-1" { throw SpeechSynthesisFailure.rejected } // The service no longer accepts the cached token.
            return audio
        })

        let result = try await synthesizer.synthesize("测试文本", apiKey: "")
        #expect(result == audio, "the report is still read with Edge instead of falling back")
        #expect(sentTokens.value == ["token-1", "token-2"])
    }

    @Test("A request rejected twice gives up after one retry")
    func givesUpAfterSecondRejection() async throws {
        let tokenFetchCount = LockIsolated(0)
        let tokenStore = EdgeTTSTokenStore {
            tokenFetchCount.withValue { $0 += 1 }
            return EdgeTTSTokenStore.EndpointInfo(region: "eastus", token: "token-\(tokenFetchCount.value)",
                                                  expiresAt: Date().addingTimeInterval(3600))
        }
        let posts = LockIsolated(0)
        let synthesizer = EdgeTTSSpeechSynthesizer(voice: "zh-CN-XiaoxiaoNeural", tokenStore: tokenStore, postHandler: { _, _, _ in
            posts.withValue { $0 += 1 }
            throw SpeechSynthesisFailure.rejected
        })

        await #expect(throws: SpeechSynthesisFailure.rejected) {
            _ = try await synthesizer.synthesize("测试文本", apiKey: "")
        }
        #expect(posts.value == 2)
        #expect(tokenFetchCount.value == 2)
        // The rejected token is not reused: the next reading fetches a new one.
        _ = try? await synthesizer.synthesize("测试文本", apiKey: "")
        #expect(tokenFetchCount.value == 4)
    }

    @Test("Integrates cleanly with ChunkedSpeechSynthesizer for multi-piece texts")
    func integratesWithChunkedSynthesizer() async throws {
        let pieceCount = LockIsolated(0)
        let tokenStore = EdgeTTSTokenStore {
            EdgeTTSTokenStore.EndpointInfo(
                region: "eastus",
                token: "token",
                expiresAt: Date().addingTimeInterval(3600)
            )
        }

        let edgeSynthesizer = EdgeTTSSpeechSynthesizer(
            voice: "zh-CN-XiaoxiaoNeural",
            tokenStore: tokenStore,
            postHandler: { _, _, _ in
                pieceCount.withValue { $0 += 1 }
                return Data([0xFF, 0xF3, 0x64, 0xC4, UInt8(pieceCount.value)])
            }
        )

        let chunked = ChunkedSpeechSynthesizer(base: edgeSynthesizer, joinsWAV: false)
        let sentence1 = String(repeating: "这是一段长句子。", count: 15)
        let sentence2 = String(repeating: "这是第二段长句子。", count: 15)
        let longText = sentence1 + sentence2

        let combinedAudio = try await chunked.synthesize(longText, apiKey: "")

        #expect(pieceCount.value > 1)
        #expect(!combinedAudio.isEmpty)
    }
}

private final class LockIsolated<Value>: @unchecked Sendable {
    private let lock = NSLock()
    private var _value: Value

    init(_ value: Value) {
        self._value = value
    }

    var value: Value {
        lock.lock()
        defer { lock.unlock() }
        return _value
    }

    func withValue<R>(_ body: (inout Value) -> R) -> R {
        lock.lock()
        defer { lock.unlock() }
        return body(&_value)
    }
}
