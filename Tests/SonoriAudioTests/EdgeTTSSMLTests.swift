import Foundation
import Testing
@testable import SonoriAudio

@Suite("Edge TTS SSML")
struct EdgeTTSSMLTests {
    @Test("Builds valid SSML with XML escaping and locale derivation")
    func buildsValidSSML() throws {
        let ssml = try EdgeTTSSSML.build(
            text: "Hello <World> & \"Friends\"!",
            voice: "zh-CN-XiaoxiaoNeural",
            rate: "+10%",
            pitch: "+2Hz",
            volume: "+5%"
        )

        let expected = "<speak version=\"1.0\" xmlns=\"http://www.w3.org/2001/10/synthesis\" xml:lang=\"zh-CN\"><voice name=\"zh-CN-XiaoxiaoNeural\"><prosody rate=\"+10%\" pitch=\"+2Hz\" volume=\"+5%\">Hello &lt;World&gt; &amp; &quot;Friends&quot;!</prosody></voice></speak>"
        #expect(ssml == expected)
    }

    @Test("Sanitizes ASCII control characters to spaces")
    func sanitizesControlCharacters() throws {
        let textWithControlChars = "Hello\u{0000}\u{0007}World\u{001B}!"
        let ssml = try EdgeTTSSSML.build(
            text: textWithControlChars,
            voice: "en-US-JennyNeural"
        )

        #expect(ssml.contains("Hello  World !"))
    }

    @Test("Throws error when input text is empty or blank")
    func throwsOnEmptyText() {
        #expect(throws: SpeechSynthesisFailure.configuration) {
            _ = try EdgeTTSSSML.build(text: "   \u{0000}   ", voice: "zh-CN-XiaoxiaoNeural")
        }
    }
}
