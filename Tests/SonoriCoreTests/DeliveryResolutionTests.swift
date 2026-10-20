import XCTest
import SonoriAudio
@testable import SonoriCore

/// #261: the voice is the user's, the persona only words and (by default) colours it, and a
/// delivery chosen on the speaker replaces the persona's own tone and prosody.
final class DeliveryResolutionTests: XCTestCase {
    private let catalog = PersonaLibraryLoader.bundled()

    func testPersonaNeverReplacesTheChosenVoice() {
        var voice = VoiceProfile(voiceID: "zh_female_vv_uranus_bigtts", language: "zh-CN", provider: "doubao")
        voice.style = "sajiao"
        let result = PersonaResolution(voice: voice, reading: ReadingSettings(), catalog: catalog)
        XCTAssertEqual(result.voiceID, "zh_female_vv_uranus_bigtts", "sajiao binds a Doubao voice in its file; the user's choice still wins")
        XCTAssertEqual(result.delivery.persona?.tone, catalog["sajiao"]?.tones[.chinese]?.tone, "without a delivery the persona's own tone colours the voice")
        var minimax = voice; minimax.provider = "minimax"; minimax.voiceID = "wumei_yujie"
        let numeric = PersonaResolution(voice: minimax, reading: ReadingSettings(), catalog: catalog)
        XCTAssertEqual(numeric.voiceID, "wumei_yujie")
        XCTAssertEqual(numeric.delivery.prosody, catalog["sajiao"]?.prosody, "a vendor without instructions still gets the persona's prosody")
    }

    func testChosenDeliveryReplacesThePersonaToneAndProsody() throws {
        var voice = VoiceProfile(voiceID: "zh_female_vv_uranus_bigtts", language: "zh-CN", provider: "doubao")
        voice.style = "sajiao"; voice.delivery = "mature"
        let mature = try XCTUnwrap(DeliveryCatalog["mature"])
        let result = PersonaResolution(voice: voice, reading: ReadingSettings(), catalog: catalog)
        XCTAssertEqual(result.voiceID, "zh_female_vv_uranus_bigtts")
        XCTAssertEqual(result.delivery.persona?.tone, mature.tones[.chinese]?.tone, "the instruction is the delivery's, not sajiao's")
        XCTAssertEqual(result.persona?.id, "sajiao", "the persona still words the summary")
        var minimax = voice; minimax.provider = "minimax"
        XCTAssertEqual(PersonaResolution(voice: minimax, reading: ReadingSettings(), catalog: catalog).delivery.prosody, mature.prosody)
        // 自然 is an explicit choice: no instruction and neutral prosody even under a coloured persona.
        voice.delivery = "natural"
        XCTAssertEqual(PersonaResolution(voice: voice, reading: ReadingSettings(), catalog: catalog).delivery, .plain)
        // A custom instruction goes to the vendor verbatim, with or without a persona.
        voice.delivery = DeliveryPreset.customID; voice.deliveryCue = "像资深同事汇报，不急不躁。"; voice.style = nil
        XCTAssertEqual(PersonaResolution(voice: voice, reading: ReadingSettings(), catalog: catalog).delivery.persona?.cue, "像资深同事汇报，不急不躁。")
        voice.deliveryCue = String(repeating: "稳", count: 80)
        XCTAssertEqual(PersonaResolution(voice: voice, reading: ReadingSettings(), catalog: catalog).delivery.persona?.cue.count, DeliveryPreset.customCueLimit, "kept inside the vendors' instruction limit")
        // An unknown id or an empty custom cue falls back to the persona's own delivery.
        voice.delivery = "gone"; voice.style = "sajiao"
        XCTAssertEqual(PersonaResolution(voice: voice, reading: ReadingSettings(), catalog: catalog).delivery.persona?.tone, catalog["sajiao"]?.tones[.chinese]?.tone)
    }
}
