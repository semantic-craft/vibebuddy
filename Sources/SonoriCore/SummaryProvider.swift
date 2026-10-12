import Foundation

/// Model defaults adapted from VibeBuddy's MIT CompletionSummaryConfiguration.
/// Endpoints use Chat Completions; models remain editable as catalogs change.
public enum SummaryProvider: String, Codable, CaseIterable, Sendable {
    case deepseek, qwen, openai, gemini, minimax, doubao, grok, custom
    public var label: String {
        switch self {
        case .deepseek: "DeepSeek"; case .qwen: "千问"; case .openai: "OpenAI"; case .gemini: "Gemini"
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
