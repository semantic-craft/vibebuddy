import Foundation

/// Ported from VibeBuddy (VibeBuddyKit/VoiceStyle.swift, 2026-10-13).
/// A persona for read-aloud: serious, coquettish or sultry.
///
/// Listening tests (2026-09-26) settled what a persona has to be. An
/// instruction alone — Volcengine's `context_texts`, Alibaba's `instruction` —
/// barely moves a neutral voice reading a neutral report: both models follow
/// the *meaning* of the text far more than the note about delivery. What the
/// owner could hear was three levers pulled together:
///
/// 1. a voice that already carries the persona (`voice(for:language:)`),
/// 2. a concrete, multi-dimensional delivery note (`persona(_:)`), and
/// 3. wording written in the persona (`wording(_:)`), which the speech summary
///    prompt applies before any audio exists.
///
/// So a style owns all three. `.standard` is the pre-existing behaviour and
/// pulls none of them: the request is exactly what it was before styles.
public enum VoiceStyle: String, Sendable, CaseIterable, Equatable, Hashable {
    case standard
    case serious
    case coquettish
    case sultry

    /// Sonori's UI is Chinese-only.
    public var display: String {
        switch self {
        case .standard: "标准"
        case .serious: "严肃播报"
        case .coquettish: "清甜"
        case .sultry: "微醺"
        }
    }

    /// The delivery note, in the language being spoken — a note in another
    /// language reads to the vendor as a language switch. `nil` for `.standard`.
    public func persona(_ language: VoiceLanguage) -> VoicePersona? {
        switch (self, language) {
        case (.standard, _), (_, .korean):
            return nil
        case (.serious, .chinese):
            return .init(tone: "严肃冷静、公事公办的新闻播报",
                         speaker: "严肃端庄的新闻播音员，语气沉稳克制，吐字清晰，不带笑意。", language)
        case (.serious, .japanese):
            return .init(tone: "冷静で厳格なニュース読み", speaker: "落ち着いたニュースの語り手。明瞭な発音で、抑制された口調。", language)
        case (.serious, .english):
            return .init(tone: "serious, calm, matter-of-fact newsreader",
                         speaker: "A serious news anchor: steady, restrained, crisp diction, no smile in the voice.", language)
        case (.coquettish, .chinese):
            return .init(tone: "清甜轻快、带一点俏皮",
                         speaker: "清甜明亮的声音，语调轻快自然，带一点俏皮，吐字清楚。", language)
        case (.coquettish, .japanese):
            return .init(tone: "甘く可愛らしい", speaker: "明るく柔らかな声。軽やかで、少し茶目っ気のある自然な口調。", language)
        case (.coquettish, .english):
            return .init(tone: "sweet, bright and lightly playful",
                         speaker: "A warm, clear voice with a light rhythm and a gently playful smile.", language)
        case (.sultry, .chinese):
            return .init(tone: "慵懒温柔、略带俏皮暧昧",
                         speaker: "温柔松弛的声音，语速舒缓，略带俏皮暧昧，表达含蓄自然。", language)
        case (.sultry, .japanese):
            return .init(tone: "低く息混じりで、ゆったりとした", speaker: "穏やかで柔らかな声。ゆったりと、少し親しげな遊び心を添える。", language)
        case (.sultry, .english):
            return .init(tone: "relaxed, tender and subtly playful",
                         speaker: "A relaxed, gentle voice with unhurried pauses and a subtle, affectionate playfulness.", language)
        }
    }

    /// A voice that already carries the persona, and the model it needs. It
    /// replaces the voice picked in Settings while the style is on — the
    /// picked voice cannot carry a persona the tests showed an instruction
    /// cannot add. `nil` keeps the picked voice: `.standard`, a vendor with no
    /// such voice, a language the listed voice does not speak, or Qwen's
    /// Singapore region, where these voices were never verified.
    public func voice(for provider: VoiceProvider, language: VoiceLanguage,
                      qwenUseIntl: Bool = false) -> StyledVoice? {
        // The persona voices were verified on the Beijing endpoint only.
        guard language == .chinese, !(provider == .qwen && qwenUseIntl) else { return nil }
        switch (self, provider) {
        case (.serious, .minimax): return .init(model: MiniMaxSpeechSynthesizer.defaultModel, voice: "Chinese (Mandarin)_News_Anchor")
        case (.coquettish, .minimax): return .init(model: MiniMaxSpeechSynthesizer.defaultModel, voice: "diadia_xuemei")
        case (.sultry, .minimax): return .init(model: MiniMaxSpeechSynthesizer.defaultModel, voice: "wumei_yujie")
        case (.serious, .doubao): return .init(model: DoubaoSpeechSynthesizer.defaultModel, voice: "zh_female_zhixingnv_uranus_bigtts")
        case (.coquettish, .doubao): return .init(model: DoubaoSpeechSynthesizer.defaultModel, voice: "zh_female_sajiaoxuemei_uranus_bigtts")
        case (.sultry, .doubao): return .init(model: DoubaoSpeechSynthesizer.defaultModel, voice: "zh_female_meilinvyou_uranus_bigtts")
        case (.serious, .qwen): return .init(model: QwenSpeechSynthesizer.styledModel, voice: "xiaoxingzhi_v3.1")
        case (.coquettish, .qwen): return .init(model: QwenSpeechSynthesizer.styledModel, voice: "anyuqing_v3.1")
        case (.sultry, .qwen): return .init(model: QwenSpeechSynthesizer.styledModel, voice: "anruorou_v3.1")
        default: return nil
        }
    }

    /// How the spoken summary is worded, for the summary prompt. The facts and
    /// the length rules stay the prompt's; this only changes the voice of the
    /// prose, which is the lever the TTS models actually follow.
    public func wording(_ language: VoiceLanguage) -> String? {
        switch (self, language) {
        case (.standard, _), (_, .korean):
            return nil
        case (.serious, .chinese):
            return "播报人设：严肃的新闻播音员。用正式、克制的书面口吻，句子完整利落，不用语气词、感叹号和波浪号。"
        case (.serious, .japanese):
            return "語り手は冷静なニュースのアナウンサー。正式で簡潔な文を使い、感嘆詞や感嘆符を避ける。"
        case (.serious, .english):
            return "Persona: a serious newsreader. Formal, restrained sentences; no interjections, exclamation marks or tildes."
        case (.coquettish, .chinese):
            return "播报语气：清甜轻快，带一点小俏皮，措辞自然委婉，不撒娇求夸、不设定年龄。非露骨，只改语气，不增删事实。失败原因和最后一句保持明确，结尾只说记录里等待的行动或结果。"
        case (.coquettish, .japanese):
            return "明るく甘く、少し茶目っ気のある口調。年齢設定や露骨な表現は避け、事実を追加・省略しない。失敗原因と最後の行動は明確に伝える。"
        case (.coquettish, .english):
            return "Tone: sweet, bright and lightly playful; tactful, without age or explicit framing. Never add or drop facts. Keep failures and the final required action plain."
        case (.sultry, .chinese):
            return "播报语气：微醺般慵懒温柔，略带俏皮暧昧，停顿自然，措辞含蓄，不设定年龄、不暗示饮酒或露骨内容。只改语气，不增删事实。失败原因和最后一句保持明确，结尾只说记录里等待的行动或结果。"
        case (.sultry, .japanese):
            return "ゆったりと優しく、少し親しげな遊び心を添える。年齢や飲酒の設定、露骨な表現は避け、事実を追加・省略しない。失敗原因と最後の行動は明確に伝える。"
        case (.sultry, .english):
            return "Tone: relaxed, tender and subtly flirtatious; tactful, without age, alcohol or explicit framing. Never add or drop facts. Keep failures and the final required action plain."
        }
    }

    /// A preview line already worded in the persona, because a neutral line
    /// cannot demonstrate one — the same reason summaries are reworded.
    /// `nil` for `.standard`, whose callers keep their own line.
    public func previewLine(_ language: VoiceLanguage) -> String? {
        switch (self, language) {
        case (.standard, _), (_, .korean): return nil
        case (.serious, .japanese): return "作業が完了し、テストはすべて通過しました。次は端末での確認です。"
        case (.coquettish, .japanese): return "作業が終わったよ。テストも全部通ったの。あとは端末で確認してね。"
        case (.sultry, .japanese): return "作業は……完了しました。テストも通っています。あとは、端末での確認です。"
        case (.serious, .chinese): return "任务已经完成，测试全部通过。下一步是在手机上验收。"
        case (.serious, .english): return "The task is complete and all checks passed. Next, confirm it on your phone."
        case (.coquettish, .chinese): return "任务做好啦，测试也都通过了。接下来请在手机上检查。"
        case (.coquettish, .english): return "All done, and every check passed. Next, please check it on your phone."
        case (.sultry, .chinese): return "嗯……任务，我已经做完了。测试也都通过了呢。接下来……就等你，在手机上慢慢看。"
        case (.sultry, .english): return "Mm… the task is done. Every check passed. Now… it's just waiting for you, on your phone."
        }
    }

    /// Numeric delivery for vendors without a free-form instruction channel
    /// (MiniMax `speed`/`pitch`, Grok `speed`, Edge SSML `prosody`). These are
    /// product choices mirroring VibeBuddy's MiniMax values, not vendor-defined
    /// equivalents of the styles. Standard and serious stay neutral.
    public var prosody: VoiceProsody {
        switch self {
        case .standard, .serious: VoiceProsody(speed: 1, pitchSteps: 0)
        case .coquettish: VoiceProsody(speed: 1.05, pitchSteps: 1)
        case .sultry: VoiceProsody(speed: 0.9, pitchSteps: -1)
        }
    }

    /// A stored value this build cannot parse is `.standard` — including the
    /// retired `girlNextDoor` / `fieryGirl` tiers — because inventing a
    /// persona is worse than reading plainly.
    public init(stored: String?) {
        self = VoiceStyle(rawValue: (stored ?? "").trimmingCharacters(in: .whitespacesAndNewlines)) ?? .standard
    }
}

/// One persona's delivery note, in the two shapes the vendors document.
public struct VoicePersona: Sendable, Equatable {
    /// The tone, as a noun phrase ("清甜轻快、带一点俏皮").
    public let tone: String
    /// A description of the speaker, for a vendor whose instruction describes
    /// who is talking ("年轻活泼的女性声音，语速较快…"). Alibaba caps
    /// `instruction` at 100 characters with each Han character counting two,
    /// so every Chinese one stays under 50 characters.
    public let speaker: String
    let language: VoiceLanguage

    init(tone: String, speaker: String, _ language: VoiceLanguage) {
        self.tone = tone
        self.speaker = speaker
        self.language = language
    }

    /// A stage direction before the line, for a vendor whose examples frame
    /// the instruction as one ("用最悲伤的语气演绎下面这句话：").
    public var cue: String {
        switch language {
        case .chinese: "用\(tone)的语气演绎下面这句话："
        case .english: "Perform the next lines in a \(tone) voice:"
        case .japanese: "次の文章を、\(tone)口調で読んでください："
        case .korean: ""
        }
    }
}

/// The voice a style speaks with, and the model that voice needs — pinned,
/// because a hand-set model (a cloning resource, TTS 1.0) would reject it.
public struct StyledVoice: Sendable, Equatable {
    public let model: String
    public let voice: String
}

/// One style's numeric delivery, translated per vendor.
public struct VoiceProsody: Sendable, Equatable {
    public let speed: Double
    /// MiniMax semitone steps (-12…12).
    public let pitchSteps: Int
    /// SSML relative rate, e.g. "+5%".
    public var edgeRate: String { Self.percent((speed - 1) * 100) }
    /// SSML relative pitch; one step ≈ 4 %.
    public var edgePitch: String { Self.percent(Double(pitchSteps) * 4) }
    private static func percent(_ value: Double) -> String {
        let rounded = Int(value.rounded())
        return (rounded >= 0 ? "+" : "") + "\(rounded)%"
    }
}
