import Foundation
import SonoriAudio

/// The effective persona and delivery for one spoken language. Used by preview, playback and
/// settings. Selecting a persona never switches the voice (#261), providers or summary generation.
/// What a vendor can do with a delivery: take a natural-language direction, numeric prosody only, or nothing.
public enum DeliveryCapability: Sendable, Equatable {
    case instructions, prosodyOnly, none
    public static func of(provider: String) -> DeliveryCapability {
        guard let vendor = VoiceProvider(rawValue: provider) else { return provider == "system" ? .prosodyOnly : .none }
        // Exhaustive on purpose: a new vendor has to say what it can do with a direction.
        return switch vendor {
        case .qwen, .openai, .doubao, .gemini: .instructions
        case .edgeTTS, .minimax, .grok: .prosodyOnly
        case .mimo, .deepseek: .none
        }
    }
    /// The line the drawer shows under the delivery picker when the vendor cannot perform it.
    public var limitation: String? {
        switch self {
        case .instructions: nil
        case .prosodyOnly: "这个服务不接受语气指令，演绎只调整语速和音高，音色不变。"
        case .none: "这个服务不接受语气指令，也不调语速；演绎在这里不生效。"
        }
    }
}

public struct PersonaResolution: Sendable {
    public let persona: Persona?
    public let delivery: SpeechDelivery
    public let wording: String?
    public let previewLine: String?
    public let language: VoiceLanguage?
    public let voiceID: String

    public init(voice: VoiceProfile, reading: ReadingSettings, catalog: PersonaCatalog, qwenUseIntl: Bool = false) {
        let code = [.zh, .en, .ja, .ko].contains(reading.language) ? reading.language.rawValue : voice.language
        let language = VoiceLanguage.allCases.first { code.lowercased().hasPrefix($0.rawValue) }
        let persona = catalog[voice.style]
        self.language = language; self.persona = persona
        wording = reading.summary ? language.flatMap { persona?.wording($0) } : nil
        previewLine = language.flatMap { persona?.previewLine($0) }
        var result = SpeechDelivery.plain
        // A delivery chosen on the speaker wins; otherwise the persona's own tone and prosody.
        if let language, let chosen = DeliveryCatalog.chosen(by: voice, language: language) ?? persona?.delivery(language: language) {
            switch DeliveryCapability.of(provider: voice.provider) {
            case .instructions:
                // The cloud vendors take the direction; only the numeric ones apply prosody.
                result = SpeechDelivery(persona: chosen.persona, prosody: .neutral)
            case .prosodyOnly:
                result = SpeechDelivery(persona: nil, prosody: chosen.prosody)
                if voice.provider == VoiceProvider.grok.rawValue { result.prosody = VoiceProsody(speed: chosen.prosody.speed, pitchSteps: 0) }
            case .none: break
            }
        }
        delivery = result
        voiceID = voice.voiceID
    }

    public func systemRate(_ base: Float) -> Float {
        min(1, max(0, base * Float(delivery.prosody.speed)))
    }
    public var systemPitch: Float {
        min(2, max(0.5, Float(pow(2, Double(delivery.prosody.pitchSteps) / 12))))
    }
}
