import Foundation

public enum ReadingLanguage: String, Codable, CaseIterable, Sendable {
    case original, voice, zh, en, ja, ko
    public var label: String { switch self { case .original: "原语言"; case .voice: "跟随音色"; case .zh: "中文"; case .en: "英文"; case .ja: "日文"; case .ko: "韩语" } }
    public func accepts(_ voiceLanguage: String, provider: String = "system") -> Bool {
        self == .original || self == .voice || provider == "grok" || voiceLanguage.lowercased().hasPrefix(rawValue)
    }
}
public struct ReadingSettings: Codable, Equatable, Sendable {
    public func resolved(for voiceLanguage: String) -> Self {
        var result = self
        if language == .voice { result.language = [.zh, .en, .ja, .ko].first { voiceLanguage.lowercased().hasPrefix($0.rawValue) } ?? .voice }
        return result
    }
    public var summary = false
    public var language: ReadingLanguage = .original
    /// Transient persona wording for a styled voice's summary; never stored.
    public var contentStyle = ContentStyleConfiguration()
    public var styleWording: String?
    enum CodingKeys: String, CodingKey { case summary, language }
    public init() {}
}
/// User-selected text endpoint; contains no credentials and is independent of speech providers.
public struct TextServiceSettings: Codable, Equatable, Sendable {
    public var id = UUID()
    public var provider: SummaryProvider?
    /// nil preserves the Qwen-first policy for old configurations.
    public var geminiFallback: Bool?
    public var endpoint = ""
    public var model = ""
    public init() {}
    public func validatedURL() throws -> URL {
        guard let url = URL(string: endpoint), url.scheme == "https", let host = url.host, !host.isEmpty,
              url.user == nil, url.password == nil, url.query == nil, url.fragment == nil,
              !model.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { throw TextProcessingFailure.configuration }
        return url
    }
}
public struct ProcessedText: Codable, Equatable, Sendable {
    public let text: String
    public let settings: ReadingSettings
    public let model: String
    public let createdAt: Date
    public var fallbackReason: String?
    public init(text: String, settings: ReadingSettings, model: String, createdAt: Date = .now) {
        self.text = text; self.settings = settings; self.model = model; self.createdAt = createdAt
    }
}
public enum TextProcessingFailure: String, Error, Sendable {
    case configuration, missingKey, inputTooLong, network, rejected, invalidOutput, languageMismatch, fallbackFailed
    /// Reading the stored service key from the keychain gave up within its budget
    /// (#156): callers surface this instead of hanging on an off-screen dialog.
    case keychainTimedOut
    /// The keychain refused to hand over the stored key; it is still there.
    case keychainDenied
    public var message: String {
        switch self {
        case .configuration: "请先配置摘要与翻译服务。"
        case .fallbackFailed: "千问与 Gemini 备用均失败；原文已保留，可手动重试。"
        case .missingKey: "摘要服务缺少 Sonori 专用凭据。"
        case .inputTooLong: "原文超过 12000 字符；未截断发送。"
        case .network: "文本处理请求失败；原文已保留。"
        case .rejected: "文本服务拒绝请求；请检查模型及凭据。"
        case .invalidOutput: "文本服务未返回完整有效结果；原文已保留。"
        case .languageMismatch: "返回文本与目标语言不匹配；未用于播报。"
        case .keychainTimedOut: "钥匙串读取超时；请稍后重试。"
        case .keychainDenied: "钥匙串未允许 Sonori 读取摘要凭据；请在系统提示中允许后重试。"
        }
    }
}

// Grok voices are multilingual. Resolve the request language on a value copy,
// never by migrating a saved voice or changing an already queued reading target.
extension VoiceProfile {
    public func forReading(_ reading: ReadingLanguage) -> Self {
        guard provider == "grok" else { return self }
        var result = self
        switch reading {
        case .ja: result.language = "ja-JP"
        case .zh: result.language = "zh-CN"
        case .en: result.language = "en-US"
        case .ko: result.language = "ko-KR"
        case .original, .voice: break
        }
        return result
    }
}
