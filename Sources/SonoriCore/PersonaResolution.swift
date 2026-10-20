import Foundation
import SonoriAudio

/// The effective persona for one spoken language. Used by preview, playback and settings.
/// Selecting a persona never silently switches providers or enables summary generation.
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
        if let persona, let language {
            if let provider = VoiceProvider(rawValue: voice.provider) {
                result = persona.delivery(for: provider, language: language, qwenUseIntl: qwenUseIntl)
                // These adapters accept numeric prosody, not natural-language voice instructions.
                if [.edgeTTS, .minimax, .grok, .mimo].contains(provider) { result.persona = nil }
                if ![.edgeTTS, .minimax, .grok].contains(provider) { result.prosody = .neutral }
                if provider == .grok { result.prosody = VoiceProsody(speed: result.prosody.speed, pitchSteps: 0) }
            } else if voice.provider == "system" {
                result.prosody = persona.prosody
            }
        }
        delivery = result
        voiceID = result.voice?.voice ?? voice.voiceID
    }

    public func systemRate(_ base: Float) -> Float {
        min(1, max(0, base * Float(delivery.prosody.speed)))
    }
    public var systemPitch: Float {
        min(2, max(0.5, Float(pow(2, Double(delivery.prosody.pitchSteps) / 12))))
    }
}
