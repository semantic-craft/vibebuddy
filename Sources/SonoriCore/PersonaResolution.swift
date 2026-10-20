import Foundation
import SonoriAudio

/// The effective persona and delivery for one spoken language. Used by preview, playback and
/// settings. Selecting a persona never switches the voice (#261), providers or summary generation.
/// What a vendor can do with a delivery: take a natural-language direction, numeric prosody only, or nothing.
public enum DeliveryCapability: Sendable, Equatable {
    case instructions, prosodyOnly, none
    /// What this voice can do with a direction: the model is resolved the way the request
    /// resolves it (catalog pin, hand-set model, vendor default), so the UI and the wire agree (#263).
    public static func of(voice: VoiceProfile) -> DeliveryCapability {
        guard let vendor = VoiceProvider(rawValue: voice.provider) else { return of(provider: voice.provider, model: voice.model) }
        return of(provider: voice.provider, model: SpeechSynthesisConfiguration.effectiveModel(provider: vendor, voice: voice.voiceID, model: voice.model))
    }
    public static func of(provider: String, model: String? = nil) -> DeliveryCapability {
        guard let vendor = VoiceProvider(rawValue: provider) else { return provider == "system" ? .prosodyOnly : .none }
        // Exhaustive on purpose: a new vendor has to say what it can do with a direction.
        return switch vendor {
        case .doubao: DoubaoSpeechSynthesizer.acceptsDirections(model: model) ? .instructions : .none
        case .qwen, .openai, .gemini: .instructions
        case .edgeTTS, .minimax, .grok: .prosodyOnly
        case .mimo, .deepseek: .none
        }
    }
    static func vendorName(_ provider: String?) -> String {
        provider == "system" ? "系统声音" : provider.flatMap(VoiceProvider.init(rawValue:))?.display ?? "这个服务"
    }
    /// The line the drawer shows under the delivery picker when the vendor cannot perform it.
    public func limitation(provider: String?) -> String? {
        switch self {
        case .instructions: nil
        case .prosodyOnly: "\(Self.vendorName(provider)) 不支持语气指令；这里只有语速和音高会变，音色不变。"
        case .none: provider == VoiceProvider.doubao.rawValue
            ? "豆包只有 2.0 音色（seed-tts-2.0）接受语气指令；这个音色用的是旧资源，演绎在这里不生效。"
            : "这个服务不接受语气指令，也不调语速；演绎在这里不生效。"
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
            switch DeliveryCapability.of(voice: voice) {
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
