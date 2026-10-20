import Foundation
import SonoriAudio

/// How the chosen voice performs a line: the stage direction sent to vendors that take one and
/// the numeric prosody for the others. Independent of the persona (who is talking, how summaries
/// are worded) and of the voice (whose voice it is) (#261).
public struct DeliveryPreset: Identifiable, Equatable, Sendable {
    public let id: String
    public let name: String
    public let description: String
    /// The direction per language; a language without one sends no instruction.
    public let tones: [VoiceLanguage: Persona.Tone]
    public let prosody: VoiceProsody
    /// The id a speaker stores when its direction is `VoiceProfile.deliveryCue` verbatim.
    public static let customID = "custom"
    /// 自然: an explicit "no direction, neutral prosody" choice.
    public static let naturalID = "natural"
    /// Alibaba caps `instruction` at 100 units with a Han character counting two, so a direction
    /// stays within 50 characters; the drawer enforces it and resolution trims to it.
    public static let customCueLimit = 50
}

public enum DeliveryCatalog {
    public static let presets: [DeliveryPreset] = [
        DeliveryPreset(id: DeliveryPreset.naturalID, name: "自然", description: "不加指令，按音色本来的样子念", tones: [:], prosody: .neutral),
        DeliveryPreset(id: "mature", name: "沉稳成熟", description: "从容、笃定，语速略慢", tones: [
            .chinese: .init(tone: "沉稳、成熟、从容", speaker: "沉稳成熟的声音，从容笃定，语速略慢，吐字清楚。"),
            .english: .init(tone: "calm, mature, composed", speaker: "A calm, mature voice: composed and assured, slightly slower, clear diction."),
            .japanese: .init(tone: "落ち着いた、大人びた", speaker: "落ち着いた大人の声。ゆったりと確かな口調。"),
        ], prosody: VoiceProsody(speed: 0.92, pitchSteps: -1)),
        DeliveryPreset(id: "lively", name: "活泼", description: "轻快上扬，语速略快", tones: [
            .chinese: .init(tone: "轻快活泼、上扬", speaker: "轻快活泼的声音，语调上扬有精神，语速略快。"),
            .english: .init(tone: "bright, lively, upbeat", speaker: "A bright, lively voice: upbeat, energetic, a little quicker."),
            .japanese: .init(tone: "明るく元気な", speaker: "明るく元気な声。少し速めで弾む口調。"),
        ], prosody: VoiceProsody(speed: 1.08, pitchSteps: 1)),
        DeliveryPreset(id: "soft", name: "轻声", description: "放松、近距离，像在耳边说", tones: [
            .chinese: .init(tone: "放松的轻声、近距离", speaker: "放松的轻声，像在身边低声说话，语速平稳。"),
            .english: .init(tone: "soft, relaxed, close", speaker: "A soft, relaxed voice, close to the ear, steady pace."),
            .japanese: .init(tone: "柔らかく静かな", speaker: "柔らかく静かな声。近くでそっと話すような口調。"),
        ], prosody: VoiceProsody(speed: 0.95, pitchSteps: 0)),
    ]
    public static subscript(id: String?) -> DeliveryPreset? {
        guard let id else { return nil }
        return presets.first { $0.id == id }
    }
    /// The delivery a speaker chose, or nil when it follows its persona: an unknown id or an
    /// empty custom direction counts as following.
    public static func chosen(by voice: VoiceProfile, language: VoiceLanguage) -> SpeechDelivery? {
        if voice.delivery == DeliveryPreset.customID {
            let cue = String((voice.deliveryCue?.trimmingCharacters(in: .whitespacesAndNewlines) ?? "").prefix(DeliveryPreset.customCueLimit))
            guard !cue.isEmpty else { return nil }
            return SpeechDelivery(persona: VoicePersona(instruction: cue, language: language), prosody: .neutral)
        }
        guard let preset = self[voice.delivery] else { return nil }
        let tone = preset.tones[language].map { VoicePersona(tone: $0.tone, speaker: $0.speaker, language: language) }
        return SpeechDelivery(persona: tone, prosody: preset.prosody)
    }
}
