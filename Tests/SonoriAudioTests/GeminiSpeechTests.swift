import Foundation
import Testing
@testable import SonoriAudio

struct GeminiSpeechTests {
    @Test func exactTextProducesPlayableWAV() async throws {
        // A valid 24 kHz PCM16 WAV containing one sample.
        let wav = Data(base64Encoded: "UklGRiYAAABXQVZFZm10IBAAAAABAAEAwF0AAIC7AAACABAAZGF0YQIAAAAAAA==")!
        let synth = GeminiSpeechSynthesizer() { request in
            #expect(request.url?.absoluteString == "https://generativelanguage.googleapis.com/v1beta/interactions")
            #expect(request.value(forHTTPHeaderField: "x-goog-api-key") == "test-key")
            let body = try #require(JSONSerialization.jsonObject(with: request.httpBody!) as? [String: Any])
            #expect(body["store"] as? Bool == false)
            let input = try #require(body["input"] as? [[String: Any]])
            let content = try #require(input.first?["content"] as? [[String: Any]])
            #expect(content.first?["text"] as? String == "测试通过 12 项，设备验收待完成。")
            return (200, try JSONSerialization.data(withJSONObject: ["status": "completed", "steps": [["type": "model_output", "content": [["type": "audio", "mime_type": "audio/wav", "data": wav.base64EncodedString()]]]]]))
        }
        #expect(try await synth.synthesize("测试通过 12 项，设备验收待完成。", apiKey: "test-key") == wav)
    }
}
