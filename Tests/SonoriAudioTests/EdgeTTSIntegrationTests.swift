import Foundation
import Testing
@testable import SonoriAudio

@Suite("Edge TTS Integration & Catalog")
struct EdgeTTSIntegrationTests {
    @Test("VoiceProvider includes edgeTTS with keyless requirement")
    func voiceProviderIncludesEdgeTTS() {
        #expect(VoiceProvider.allCases.contains(.edgeTTS))
        #expect(!VoiceProvider.edgeTTS.requiresApiKey)
        #expect(VoiceProvider.openai.requiresApiKey)
        #expect(VoiceProvider.readAloudProviders.contains(.edgeTTS))
    }

    @Test("SpeechSynthesis provides valid Support for edgeTTS")
    func speechSynthesisSupportForEdgeTTS() {
        let support = SpeechSynthesis.support(.edgeTTS)
        #expect(support != nil)
        #expect(support?.defaultModel == EdgeTTSSpeechSynthesizer.defaultModel)
        #expect(support?.defaultVoice == EdgeTTSSpeechSynthesizer.defaultVoice)

        let config = SpeechSynthesisConfiguration(
            provider: .edgeTTS,
            model: "edge-neural",
            voice: "zh-CN-XiaoxiaoNeural"
        )
        let synth = SpeechSynthesis.synthesizer(config)
        #expect(synth != nil)
    }

    @Test("VoiceCatalog contains preset Chinese, English, and Japanese Edge TTS voices")
    func voiceCatalogContainsPresets() {
        let voices = VoiceCatalog.voices(.readAloud, .edgeTTS)
        #expect(!voices.isEmpty)

        let xiaoxiao = voices.first { $0.id == "zh-CN-XiaoxiaoNeural" }
        #expect(xiaoxiao != nil)
        #expect(xiaoxiao?.language == .chinese)

        let yunxi = voices.first { $0.id == "zh-CN-YunxiNeural" }
        #expect(yunxi != nil)

        let jenny = voices.first { $0.id == "en-US-JennyNeural" }
        #expect(jenny != nil)
        #expect(jenny?.language == .english)

        let nanami = voices.first { $0.id == "ja-JP-NanamiNeural" }
        #expect(nanami != nil)
        #expect(nanami?.language == .japanese)
    }
}
