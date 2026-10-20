import Foundation
import Testing
@testable import SonoriAudio

/// Every delivery lever a persona can pull, checked on Sonori's wire with inline personas.
struct SpeechDeliveryWireTests {
    static let sweet = VoicePersona(tone: "清甜轻快、带一点俏皮", speaker: "清甜明亮的声音，语调轻快自然，带一点俏皮，吐字清楚。", language: .chinese)
    static let sweetJa = VoicePersona(tone: "甘く可愛らしい", speaker: "明るく柔らかな声。軽やかで、少し茶目っ気のある自然な口調。", language: .japanese)
    static let seriousEn = VoicePersona(tone: "serious, calm, matter-of-fact newsreader", speaker: "A serious news anchor: steady, restrained, crisp diction, no smile in the voice.", language: .english)
    static let sultryJa = VoicePersona(tone: "低く息混じりで、ゆったりとした", speaker: "穏やかで柔らかな声。", language: .japanese)

    @Test func plainSendsNoInstructionAnywhere() {
        #expect(SpeechDelivery.plain.persona == nil && SpeechDelivery.plain.voice == nil)
        #expect(QwenSpeechSynthesizer(workspaceID: nil, useIntl: false).parameters()["instruction"] == nil)
        #expect(OpenAISpeechSynthesizer().requestBody("x")["instructions"] == nil)
        #expect(GrokSpeechSynthesizer().requestBody("x")["speed"] == nil)
        let doubao = DoubaoSpeechSynthesizer().requestBody("x")["req_params"] as? [String: Any]
        #expect(doubao?["additions"] == nil)
        let minimax = MiniMaxSpeechSynthesizer().requestBody("x")["voice_setting"] as? [String: Any]
        #expect(minimax?["speed"] as? Double == 1 && minimax?["pitch"] as? Int == 0)
    }

    @Test func qwenInstructionAndStyledVoice() {
        let delivery = SpeechDelivery(persona: Self.sweet, voice: StyledVoice(model: QwenSpeechSynthesizer.styledModel, voice: "anyuqing_v3.1"))
        let config = SpeechSynthesisConfiguration(provider: .qwen, model: QwenSpeechSynthesizer.defaultModel, voice: "longanfengyue", language: .chinese, delivery: delivery)
        #expect(config.effectiveVoice == "anyuqing_v3.1")
        #expect(config.effectiveModel == QwenSpeechSynthesizer.styledModel)
        let params = QwenSpeechSynthesizer(workspaceID: nil, useIntl: false, persona: config.persona, language: .chinese).parameters()
        #expect(params["instruction"] as? String == Self.sweet.speaker)
        // Alibaba caps `instruction` at 100 units with each Han character counting two.
        #expect(Self.sweet.speaker.count < 50)
        let plain = SpeechSynthesisConfiguration(provider: .qwen, model: "", voice: "longanfengyue", language: .chinese)
        #expect(plain.effectiveVoice == "longanfengyue")
    }

    @Test func doubaoContextTextsIsAJSONString() throws {
        let body = DoubaoSpeechSynthesizer(persona: Self.sultryJa, language: .japanese).requestBody("x")
        let params = try #require(body["req_params"] as? [String: Any])
        let additions = try #require(params["additions"] as? String)
        let object = try #require(JSONSerialization.jsonObject(with: Data(additions.utf8)) as? [String: Any])
        #expect((object["context_texts"] as? [String])?.first?.hasPrefix("次の文章を") == true)
        #expect(object["explicit_language"] as? String == "ja")
        let styled = SpeechSynthesisConfiguration(provider: .doubao, model: "", voice: "zh_female_vv_uranus_bigtts", language: .chinese,
                                                  delivery: SpeechDelivery(voice: StyledVoice(model: DoubaoSpeechSynthesizer.defaultModel, voice: "zh_female_zhixingnv_uranus_bigtts")))
        #expect(styled.effectiveVoice == "zh_female_zhixingnv_uranus_bigtts")
    }

    @Test func koreanReadingNamesTheLanguageOnTheWire() throws {
        let params = try #require(DoubaoSpeechSynthesizer(language: .korean).requestBody("x")["req_params"] as? [String: Any])
        let additions = try #require(params["additions"] as? String)
        let object = try #require(JSONSerialization.jsonObject(with: Data(additions.utf8)) as? [String: Any])
        #expect(object["explicit_language"] as? String == "ko")
        #expect(MiniMaxSpeechSynthesizer(language: .korean).requestBody("x")["language_boost"] as? String == "Korean")
        #expect(QwenSpeechSynthesizer(workspaceID: nil, useIntl: false, language: .korean).parameters()["language_hints"] as? [String] == ["ko"])
    }

    @Test func minimaxGrokEdgeProsody() {
        let slow = VoiceProsody(speed: 0.9, pitchSteps: -1), quick = VoiceProsody(speed: 1.05, pitchSteps: 1)
        let mm = MiniMaxSpeechSynthesizer(prosody: slow, language: .japanese).requestBody("x")
        let setting = mm["voice_setting"] as? [String: Any]
        #expect(setting?["speed"] as? Double == 0.9 && setting?["pitch"] as? Int == -1)
        #expect(mm["language_boost"] as? String == "Japanese")
        let styled = SpeechSynthesisConfiguration(provider: .minimax, model: "", voice: "x", language: .chinese,
                                                  delivery: SpeechDelivery(voice: StyledVoice(model: MiniMaxSpeechSynthesizer.defaultModel, voice: "wumei_yujie"), prosody: slow))
        #expect(styled.effectiveVoice == "wumei_yujie")
        #expect(GrokSpeechSynthesizer(language: .japanese, speed: quick.speed).requestBody("x")["speed"] as? Double == 1.05)
        #expect(GrokSpeechSynthesizer(speed: 9).requestBody("x")["speed"] as? Double == 1.5)
        #expect(quick.edgeRate == "+5%" && quick.edgePitch == "+4%")
        #expect(slow.edgeRate == "-10%" && slow.edgePitch == "-4%")
        #expect(VoiceProsody.neutral.edgeRate == "+0%")
    }

    @Test func openAIInstructions() {
        let body = OpenAISpeechSynthesizer(persona: Self.seriousEn).requestBody("x")
        #expect(body["instructions"] as? String == Self.seriousEn.speaker)
    }

    @Test func geminiSpeechMetadataAnnotation() async throws {
        let wav = Data(base64Encoded: "UklGRiYAAABXQVZFZm10IBAAAAABAAEAwF0AAIC7AAACABAAZGF0YQIAAAAAAA==")!
        let persona: VoicePersona? = Self.sweetJa
        let synth = GeminiSpeechSynthesizer(voice: "Leda", persona: persona) { request in
            let body = try #require(JSONSerialization.jsonObject(with: request.httpBody!) as? [String: Any])
            let content = try #require(((body["input"] as? [[String: Any]])?.first?["content"] as? [[String: Any]])?.first)
            #expect(content["text"] as? String == "テスト")
            let note = try #require((content["annotations"] as? [[String: Any]])?.first)
            #expect(note["type"] as? String == "speech_metadata")
            #expect(note["style"] as? String == persona?.speaker)
            return (200, try JSONSerialization.data(withJSONObject: ["status": "completed", "steps": [["type": "model_output", "content": [["type": "audio", "mime_type": "audio/wav", "data": wav.base64EncodedString()]]]]]))
        }
        #expect(try await synth.synthesize("テスト", apiKey: "k") == wav)
    }

    @Test func styleSupportPerProvider() {
        for provider in VoiceProvider.readAloudProviders { #expect(SpeechSynthesis.supportsStyle(provider)) }
        #expect(!SpeechSynthesis.supportsStyle(.deepseek))
    }

    @Test func catalogCarriesThePersonaVoices() {
        let qwen = VoiceCatalog.voices(.readAloud, .qwen).map(\.id)
        for id in ["xiaoxingzhi_v3.1", "anyuqing_v3.1", "anruorou_v3.1"] { #expect(qwen.contains(id)) }
        #expect(VoiceCatalog.voices(.readAloud, .doubao).contains { $0.id == "zh_female_zhixingnv_uranus_bigtts" })
        #expect(VoiceCatalog.voices(.readAloud, .gemini).count == 30)
        #expect(VoiceCatalog.voices(.readAloud, .grok).count == 28)
    }
}
