import Foundation

/// How one read-aloud request is delivered: the delivery note to the vendor and its numeric
/// prosody. The voice itself is never part of it (#261): a persona or delivery colours the
/// voice the user chose, it does not replace it. `.plain` is exactly the request before personas existed.
public struct SpeechDelivery: Sendable, Equatable {
    public var persona: VoicePersona?
    public var prosody: VoiceProsody
    public init(persona: VoicePersona? = nil, prosody: VoiceProsody = .neutral) {
        self.persona = persona; self.prosody = prosody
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
    /// True when `tone` is already a complete direction the user wrote; it goes out verbatim.
    public let verbatim: Bool

    public init(tone: String, speaker: String, language: VoiceLanguage) {
        self.tone = tone
        self.speaker = speaker
        self.language = language
        verbatim = false
    }
    /// A user's own direction, sent as written to every vendor shape.
    public init(instruction: String, language: VoiceLanguage) {
        tone = instruction; speaker = instruction; self.language = language; verbatim = true
    }

    /// A stage direction before the line, for a vendor whose examples frame
    /// the instruction as one ("用最悲伤的语气演绎下面这句话：").
    public var cue: String {
        if verbatim { return tone }
        return switch language {
        case .chinese: "用\(tone)的语气演绎下面这句话："
        case .english: "Perform the next lines in a \(tone) voice:"
        case .japanese: "次の文章を、\(tone)口調で読んでください："
        case .korean: ""
        }
    }
}

/// A voice a persona file recommends for one vendor, with the model that voice needs. Shown
/// as a suggestion (#264); never applied to a request behind the user's back (#261).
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
