import Foundation

public enum VoiceLanguage: String, CaseIterable, Sendable {
    case english = "en"
    case chinese = "zh"
    case japanese = "ja"
    case korean = "ko"

    /// BCP-47 locale string for the realtime voice session's language.
    public var bcp47: String {
        switch self {
        case .english: return "en-US"
        case .chinese: return "zh-CN"
        case .japanese: return "ja-JP"
        case .korean: return "ko-KR"
        }
    }

    /// One line appended to the system prompt to pin the reply language.
    public var replyInstruction: String {
        switch self {
        case .english: return "Always reply in English."
        case .chinese: return "Always reply in Chinese (简体中文)."
        case .japanese: return "Always reply in natural Japanese (日本語). Keep code identifiers unchanged."
        case .korean: return "Always reply in natural Korean (한국어). Keep code identifiers unchanged."
        }
    }

    /// Retained for callers using the older Qwen `language_type` API.
    /// The current synthesizer sends `language_hints` instead.
    public var qwenTTSLanguage: String {
        switch self {
        case .english: return "English"
        case .chinese: return "Chinese"
        case .japanese: return "Japanese"
        case .korean: return "Korean"
        }
    }

    public var readAloudPreview: String {
        switch self {
        case .english: "This is a voice preview. The task is complete. Device verification is still pending."
        case .chinese: "这是播报试听。任务已经完成，设备验收仍待进行。"
        case .japanese: "音声のプレビューです。作業は完了しました。端末での確認はまだ行っていません。"
        case .korean: "음성 미리 듣기입니다. 작업이 완료되었습니다. 기기 확인은 아직 진행하지 않았습니다."
        }
    }

    public var replayIntroduction: String {
        switch self {
        case .english: "Previous announcement. "
        case .chinese: "此前播报。"
        case .japanese: "前回の読み上げです。"
        case .korean: "이전 안내입니다. "
        }
    }
}
