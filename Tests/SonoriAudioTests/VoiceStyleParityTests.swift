import Foundation
import Testing
@testable import SonoriAudio

/// Every pronunciation lever VibeBuddy ships, checked on Sonori's wire (archived: https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/tts-style-parity-20261013.md).
struct VoiceStyleParityTests {
    @Test func standardSendsNoInstructionAnywhere() {
        #expect(VoiceStyle.standard.persona(.chinese) == nil)
        #expect(QwenSpeechSynthesizer(workspaceID: nil, useIntl: false).parameters()["instruction"] == nil)
        #expect(OpenAISpeechSynthesizer().requestBody("x")["instructions"] == nil)
        #expect(GrokSpeechSynthesizer().requestBody("x")["speed"] == nil)
        let doubao = DoubaoSpeechSynthesizer().requestBody("x")["req_params"] as? [String: Any]
        #expect(doubao?["additions"] == nil)
        let minimax = MiniMaxSpeechSynthesizer().requestBody("x")["voice_setting"] as? [String: Any]
        #expect(minimax?["speed"] as? Double == 1 && minimax?["pitch"] as? Int == 0)
    }

    @Test func storedValuesParseLikeVibeBuddy() {
        #expect(VoiceStyle(stored: nil) == .standard)
        #expect(VoiceStyle(stored: " sultry ") == .sultry)
        #expect(VoiceStyle(stored: "girlNextDoor") == .standard)
        #expect(VoiceStyle.allCases.map(\.display) == ["标准", "严肃播报", "清甜", "微醺"])
    }

    @Test func personasExistForZhJaEnOnly() {
        for style in VoiceStyle.allCases where style != .standard {
            for language in [VoiceLanguage.chinese, .japanese, .english] {
                #expect(style.persona(language) != nil)
                #expect(style.wording(language) != nil)
                #expect(style.previewLine(language) != nil)
            }
            #expect(style.persona(.korean) == nil)
        }
        // Alibaba caps `instruction` at 100 units with each Han character counting two.
        for style in VoiceStyle.allCases { if let p = style.persona(.chinese) { #expect(p.speaker.count < 50) } }
    }

    @Test func qwenInstructionAndStyledVoice() {
        let config = SpeechSynthesisConfiguration(provider: .qwen, model: QwenSpeechSynthesizer.defaultModel, voice: "longanfengyue", language: .chinese, style: .coquettish)
        #expect(config.effectiveVoice == "anyuqing_v3.1")
        #expect(config.effectiveModel == QwenSpeechSynthesizer.styledModel)
        let params = QwenSpeechSynthesizer(workspaceID: nil, useIntl: false, persona: config.persona, language: .chinese).parameters()
        #expect(params["instruction"] as? String == VoiceStyle.coquettish.persona(.chinese)?.speaker)
        // Singapore region keeps the picked voice: persona voices were verified on Beijing only.
        let intl = SpeechSynthesisConfiguration(provider: .qwen, model: "", voice: "longanfengyue", qwenUseIntl: true, language: .chinese, style: .coquettish)
        #expect(intl.effectiveVoice == "longanfengyue")
    }

    @Test func doubaoContextTextsIsAJSONString() throws {
        let body = DoubaoSpeechSynthesizer(persona: VoiceStyle.sultry.persona(.japanese), language: .japanese).requestBody("x")
        let params = try #require(body["req_params"] as? [String: Any])
        let additions = try #require(params["additions"] as? String)
        let object = try #require(JSONSerialization.jsonObject(with: Data(additions.utf8)) as? [String: Any])
        #expect((object["context_texts"] as? [String])?.first?.hasPrefix("次の文章を") == true)
        #expect(object["explicit_language"] as? String == "ja")
        let styled = SpeechSynthesisConfiguration(provider: .doubao, model: "", voice: "zh_female_vv_uranus_bigtts", language: .chinese, style: .serious)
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
        let mm = MiniMaxSpeechSynthesizer(style: .sultry, language: .japanese).requestBody("x")
        let setting = mm["voice_setting"] as? [String: Any]
        #expect(setting?["speed"] as? Double == 0.9 && setting?["pitch"] as? Int == -1)
        #expect(mm["language_boost"] as? String == "Japanese")
        #expect(SpeechSynthesisConfiguration(provider: .minimax, model: "", voice: "x", language: .chinese, style: .sultry).effectiveVoice == "wumei_yujie")
        #expect(GrokSpeechSynthesizer(language: .japanese, speed: VoiceStyle.coquettish.prosody.speed).requestBody("x")["speed"] as? Double == 1.05)
        #expect(GrokSpeechSynthesizer(speed: 9).requestBody("x")["speed"] as? Double == 1.5)
        #expect(VoiceStyle.coquettish.prosody.edgeRate == "+5%" && VoiceStyle.coquettish.prosody.edgePitch == "+4%")
        #expect(VoiceStyle.sultry.prosody.edgeRate == "-10%" && VoiceStyle.sultry.prosody.edgePitch == "-4%")
        #expect(VoiceStyle.standard.prosody.edgeRate == "+0%")
    }

    @Test func openAIInstructions() {
        let body = OpenAISpeechSynthesizer(persona: VoiceStyle.serious.persona(.english)).requestBody("x")
        #expect(body["instructions"] as? String == VoiceStyle.serious.persona(.english)?.speaker)
    }

    @Test func geminiSpeechMetadataAnnotation() async throws {
        let wav = Data(base64Encoded: "UklGRiYAAABXQVZFZm10IBAAAAABAAEAwF0AAIC7AAACABAAZGF0YQIAAAAAAA==")!
        let persona = VoiceStyle.coquettish.persona(.japanese)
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

    @Test func catalogCarriesPersonaVoicesAndVibeBuddySuperset() {
        let qwen = VoiceCatalog.voices(.readAloud, .qwen).map(\.id)
        for id in ["xiaoxingzhi_v3.1", "anyuqing_v3.1", "anruorou_v3.1"] { #expect(qwen.contains(id)) }
        #expect(VoiceCatalog.voices(.readAloud, .doubao).contains { $0.id == "zh_female_zhixingnv_uranus_bigtts" })
        #expect(VoiceCatalog.voices(.readAloud, .gemini).count == 30)
        #expect(VoiceCatalog.voices(.readAloud, .grok).count == 28)
    }
}
