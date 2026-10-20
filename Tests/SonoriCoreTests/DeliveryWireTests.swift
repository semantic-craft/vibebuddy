import XCTest
@testable import SonoriAudio
@testable import SonoriCore

/// #263: a delivery reaches the vendor as its instruction while the speaker stays the user's;
/// vendors or models that cannot take one are told apart instead of faked.
final class DeliveryWireTests: XCTestCase {
    private let catalog = PersonaLibraryLoader.bundled()
    private func doubao(_ delivery: String?, cue: String? = nil, style: String? = "sajiao", model: String? = nil) -> (speaker: String?, cue: String?) {
        var voice = VoiceProfile(voiceID: "zh_female_vv_uranus_bigtts", language: "zh-CN", provider: "doubao", model: model)
        voice.style = style; voice.delivery = delivery; voice.deliveryCue = cue
        let resolved = PersonaResolution(voice: voice, reading: ReadingSettings(), catalog: catalog)
        let body = DoubaoSpeechSynthesizer(model: model ?? "", voice: resolved.voiceID, persona: resolved.delivery.persona, language: .chinese).requestBody("x")
        let params = body["req_params"] as? [String: Any]
        let additions = (params?["additions"] as? String).flatMap { try? JSONSerialization.jsonObject(with: Data($0.utf8)) as? [String: Any] }
        return (params?["speaker"] as? String, (additions?["context_texts"] as? [String])?.first)
    }

    func testDoubaoKeepsTheSpeakerAndSwapsOnlyTheDirection() throws {
        let persona = doubao(nil), mature = doubao("mature"), natural = doubao("natural"), custom = doubao(DeliveryPreset.customID, cue: "像老同事汇报。")
        for request in [persona, mature, natural, custom] { XCTAssertEqual(request.speaker, "zh_female_vv_uranus_bigtts") }
        XCTAssertEqual(persona.cue, "用\(try XCTUnwrap(catalog["sajiao"]?.tones[.chinese]?.tone))的语气演绎下面这句话：")
        XCTAssertEqual(mature.cue, "用\(try XCTUnwrap(DeliveryCatalog["mature"]?.tones[.chinese]?.tone))的语气演绎下面这句话：")
        XCTAssertNil(natural.cue, "自然 sends no direction even under a coloured persona")
        XCTAssertEqual(custom.cue, "像老同事汇报。")
    }

    func testVendorWithoutDirectionsGetsOnlyTheProsody() {
        var voice = VoiceProfile(voiceID: "zh-CN-XiaoxiaoNeural", language: "zh-CN", provider: "edgeTTS")
        voice.delivery = "soft"
        let edge = PersonaResolution(voice: voice, reading: ReadingSettings(), catalog: catalog).delivery
        XCTAssertNil(edge.persona); XCTAssertEqual(edge.prosody, DeliveryCatalog["soft"]?.prosody)
        XCTAssertEqual(DeliveryCapability.of(voice: voice), .prosodyOnly)
    }

    func testDoubaoDirectionsNeedTheTwoPointZeroResource() {
        XCTAssertEqual(DeliveryCapability.of(voice: VoiceProfile(voiceID: "zh_female_vv_uranus_bigtts", language: "zh-CN", provider: "doubao")), .instructions, "no hand-set model resolves to the vendor default")
        XCTAssertEqual(DeliveryCapability.of(provider: "doubao", model: nil), .instructions)
        XCTAssertEqual(DeliveryCapability.of(provider: "doubao", model: DoubaoSpeechSynthesizer.defaultModel), .instructions)
        XCTAssertEqual(DeliveryCapability.of(provider: "doubao", model: "volc.service_type.10029"), .none, "a hand-set 1.0 resource id cannot take context_texts")
        XCTAssertTrue(DeliveryCapability.of(provider: "doubao", model: "volc.service_type.10029").limitation(provider: "doubao")?.contains("2.0") == true)
        let legacy = doubao("mature", model: "volc.service_type.10029")
        XCTAssertEqual(legacy.speaker, "zh_female_vv_uranus_bigtts"); XCTAssertNil(legacy.cue, "no direction on a resource that would reject it")
    }
}
