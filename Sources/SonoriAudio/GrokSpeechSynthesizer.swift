import Foundation

/// xAI REST TTS. Credentials are supplied by Sonori's voice credential store.
public struct GrokSpeechSynthesizer: SpeechSynthesizer {
    // The endpoint does not accept a model field; this is local routing metadata.
    public static let defaultModel = "tts"
    public static let defaultVoice = "eve"
    private let voice: String
    private let language: VoiceLanguage
    private let speed: Double
    public init(voice: String = defaultVoice, language: VoiceLanguage = .english, speed: Double = 1) {
        self.voice = voice.isEmpty ? Self.defaultVoice : voice
        self.language = language
        // Documented range 0.7…1.5.
        self.speed = min(1.5, max(0.7, speed))
    }
    func requestBody(_ text: String) -> [String: Any] {
        var body: [String: Any] = ["text": text, "voice_id": voice, "language": language.rawValue]
        if speed != 1 { body["speed"] = speed }
        return body
    }
    public func synthesize(_ text: String, apiKey: String) async throws -> Data {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !apiKey.isEmpty, !text.isEmpty, text.count <= 60_000 else { throw SpeechSynthesisFailure.configuration }
        let body = try JSONSerialization.data(withJSONObject: requestBody(text))
        return try await SpeechSynthesisHTTP.postRaw(URL(string: "https://api.x.ai/v1/tts")!,
            headers: ["Authorization": "Bearer \(apiKey)", "Content-Type": "application/json", "Accept": "audio/mpeg"],
            body: body, notFoundIsConfiguration: true)
    }
    public struct Voice: Decodable, Sendable, Equatable {
        public let voiceID: String
        public let name: String
        public let language: String?
        enum CodingKeys: String, CodingKey { case voiceID = "voice_id", name, language }
    }
    public static func voices(apiKey: String) async throws -> [Voice] {
        guard !apiKey.isEmpty else { throw SpeechSynthesisFailure.configuration }
        let data = try await SpeechSynthesisHTTP.postRaw(URL(string: "https://api.x.ai/v1/tts/voices")!,
            headers: ["Authorization": "Bearer \(apiKey)", "Accept": "application/json"], body: Data(), method: "GET", notFoundIsConfiguration: true)
        struct Response: Decodable { let voices: [Voice] }
        guard let response = try? JSONDecoder().decode(Response.self, from: data),
              !response.voices.isEmpty, response.voices.allSatisfy({ !$0.voiceID.isEmpty && !$0.name.isEmpty }) else {
            throw SpeechSynthesisFailure.transport
        }
        return response.voices
    }
}
