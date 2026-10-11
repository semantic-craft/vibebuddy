import Testing
@testable import SonoriAudio

struct ExplicitVoiceTests {
    @Test func assignedVoiceSurvivesStyleAndLanguageSelection() {
        let config = SpeechSynthesisConfiguration(provider: .minimax, model: "test-model",
            voice: "my-agent-voice", style: .sultry, language: .chinese)
        #expect(config.effectiveVoice == "my-agent-voice")
        #expect(config.effectiveModel == "test-model")
        let japanese = SpeechSynthesisConfiguration(provider: .qwen, model: "test-model",
            voice: "longanqian", language: .japanese)
        #expect(japanese.voice == "longanqian")
        #expect(VoiceCatalog.search("no-such-voice", in: VoiceCatalog.voices(.readAloud, .qwen)).isEmpty)
    }
}
