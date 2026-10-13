import Foundation

/// Provider identity only. Credentials are injected into synthesize, never loaded here.
public enum VoiceProvider: String, CaseIterable, Sendable, Codable {
    case grok, qwen, openai, doubao, minimax, gemini, mimo, deepseek, edgeTTS
    public static var readAloudProviders: [Self] { allCases.filter { SpeechSynthesis.support($0) != nil } }
    public var display: String {
        switch self {
        case .qwen: "Qwen (DashScope)"
        case .openai: "OpenAI"
        case .grok: "Grok"
        case .doubao: "Doubao (Volcengine)"
        case .minimax: "MiniMax"
        case .gemini: "Gemini"
        case .mimo: "小米 MiMo"
        case .deepseek: "DeepSeek"
        case .edgeTTS: "Edge TTS (Microsoft)"
        }
    }
    public var requiresApiKey: Bool {
        switch self {
        case .edgeTTS: false
        default: true
        }
    }
}
