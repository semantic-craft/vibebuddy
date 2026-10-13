import Foundation

/// Model defaults adapted from VibeBuddy's MIT CompletionSummaryConfiguration.
/// Endpoints use Chat Completions; models remain editable as catalogs change.
public enum SummaryProvider: String, Codable, CaseIterable, Sendable {
    case deepseek, qwen, openai, gemini, minimax, doubao, grok, custom
    public var label: String {
        switch self {
        case .deepseek: "DeepSeek"; case .qwen: "千问 Qwen 3.8（中国区）"; case .openai: "OpenAI"; case .gemini: "Gemini"
        case .minimax: "MiniMax"; case .doubao: "豆包"; case .grok: "Grok"; case .custom: "自定义兼容服务"
        }
    }
    public var endpoint: String {
        switch self {
        case .deepseek: "https://api.deepseek.com/chat/completions"
        case .qwen: "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions"
        case .openai: "https://api.openai.com/v1/chat/completions"
        case .gemini: "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
        case .minimax: "https://api.minimax.cn/v1/chat/completions"
        case .doubao: "https://ark.cn-beijing.volces.com/api/v3/chat/completions"
        case .grok: "https://api.x.ai/v1/chat/completions"
        case .custom: ""
        }
    }
    /// Provider-specific request fields, following VibeBuddy's CompletionSummaryHTTP.
    /// Qwen 3.x models think by default on DashScope's OpenAI-compatible endpoint; summaries
    /// must not wait for or pay for hidden reasoning, so thinking is turned off explicitly.
    public var extraBody: [String: Any] {
        switch self {
        case .qwen: ["enable_thinking": false, "max_tokens": 2400]
        default: [:]
        }
    }
    /// The voice provider whose stored key this summary provider can reuse (same DashScope key).
    public var sharedVoiceProvider: String? { self == .qwen ? "qwen" : nil }
    public var models: [String] {
        switch self {
        case .deepseek: ["deepseek-flash"]
        case .qwen: ["qwen3.8-flash"]
        case .openai: ["gpt-5.6-luna"]
        case .gemini: ["gemini-3.8-flash", "gemini-3.5-flash-lite"]
        case .minimax: ["MiniMax-M3.1-Flash-Preview"]
        case .grok: ["grok-4.7"]
        case .doubao, .custom: []
        }
    }
}
