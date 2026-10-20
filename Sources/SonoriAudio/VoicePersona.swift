import Foundation

/// How one read-aloud request is delivered: the persona's note to the vendor, the voice the
/// persona speaks with (when it has one for this vendor), and its numeric prosody. Built by
/// `SonoriCore.Persona` from a persona file; `.plain` is exactly the request before personas existed.
public struct SpeechDelivery: Sendable, Equatable {
    public var persona: VoicePersona?
    public var voice: StyledVoice?
    public var prosody: VoiceProsody
    public init(persona: VoicePersona? = nil, voice: StyledVoice? = nil, prosody: VoiceProsody = .neutral) {
        self.persona = persona; self.voice = voice; self.prosody = prosody
    }
    public static let plain = SpeechDelivery()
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
    public let language: VoiceLanguage

    public init(tone: String, speaker: String, language: VoiceLanguage) {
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

/// The voice a persona speaks with, and the model that voice needs — pinned,
/// because a hand-set model (a cloning resource, TTS 1.0) would reject it.
public struct StyledVoice: Sendable, Equatable {
    public let model: String
    public let voice: String
    public init(model: String, voice: String) { self.model = model; self.voice = voice }
}

/// One persona's numeric delivery, translated per vendor (MiniMax `speed`/`pitch`,
/// Grok `speed`, Edge SSML `prosody`).
public struct VoiceProsody: Sendable, Equatable {
    public let speed: Double
    /// MiniMax semitone steps (-12…12).
    public let pitchSteps: Int
    public init(speed: Double, pitchSteps: Int) { self.speed = speed; self.pitchSteps = pitchSteps }
    public static let neutral = VoiceProsody(speed: 1, pitchSteps: 0)
    /// SSML relative rate, e.g. "+5%".
    public var edgeRate: String { Self.percent((speed - 1) * 100) }
    /// SSML relative pitch; one step ≈ 4 %.
    public var edgePitch: String { Self.percent(Double(pitchSteps) * 4) }
    private static func percent(_ value: Double) -> String {
        let rounded = Int(value.rounded())
        return (rounded >= 0 ? "+" : "") + "\(rounded)%"
    }
}
