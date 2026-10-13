import Foundation

/// MiMo returns base64 audio in a chat-completion envelope. Only fixed delivery
/// text is sent; voice design, cloning and text rewriting are not enabled.
public struct MiMoSpeechSynthesizer: SpeechSynthesizer {
    public static let defaultModel = "mimo-v2.5-tts"
    public static let defaultVoice = "茉莉"
    let model: String
    let voice: String

    public init(model: String = defaultModel, voice: String = defaultVoice) {
        self.model = model.isEmpty ? Self.defaultModel : model
        self.voice = voice.isEmpty ? Self.defaultVoice : voice
    }

    public func synthesize(_ text: String, apiKey: String) async throws -> Data {
        let text = try SpeechSynthesisHTTP.checkedText(text, apiKey: apiKey)
        let data = try await SpeechSynthesisHTTP.post(URL(string: "https://api.xiaomimimo.com/v1/chat/completions")!,
            headers: ["api-key": apiKey],
            body: ["model": model, "stream": false,
                   "messages": [["role": "assistant", "content": text]],
                   "audio": ["format": "mp3", "voice": voice]])
        return try Self.audio(from: data)
    }

    static func audio(from data: Data) throws -> Data {
        guard let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let choices = root["choices"] as? [[String: Any]],
              let choice = choices.first, choice["finish_reason"] as? String == "stop",
              let message = choice["message"] as? [String: Any],
              let audio = message["audio"] as? [String: Any],
              let encoded = audio["data"] as? String else { throw SpeechSynthesisFailure.transport }
        guard !encoded.isEmpty else { throw SpeechSynthesisFailure.emptyAudio }
        guard let bytes = Data(base64Encoded: encoded) else { throw SpeechSynthesisFailure.transport }
        guard !bytes.isEmpty else { throw SpeechSynthesisFailure.emptyAudio }
        guard bytes.count <= SpeechSynthesisHTTP.maximumBytes else { throw SpeechSynthesisFailure.excessiveAudio }
        return bytes
    }
}
