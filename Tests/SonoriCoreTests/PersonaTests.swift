import XCTest
import SonoriAudio
@testable import SonoriCore

/// Personas are files: the bundled ones must parse, bind the verified voices, and drive the
/// vendor delivery; the user folder is seeded from the bundle and overrides it.
final class PersonaTests: XCTestCase {
    func testBundledPersonasParseWithVoicesWordingAndExamples() throws {
        let catalog = PersonaLibraryLoader.bundled()
        XCTAssertEqual(catalog.personas.map(\.id), ["serious", "coquettish", "sultry", "sajiao", "huola"])
        XCTAssertEqual(catalog.personas.map(\.name), ["严肃播报", "清甜", "微醺", "撒娇少女", "火辣少妇"])
        for persona in catalog.personas {
            XCTAssertNotNil(persona.wording(.chinese), persona.id)
            XCTAssertNotNil(persona.tone(.chinese), persona.id)
            XCTAssertNotNil(persona.previewLine(.chinese), persona.id)
            XCTAssertEqual(Set(persona.voices.keys), [.minimax, .doubao, .qwen], persona.id)
            // Alibaba caps `instruction` at 100 units with each Han character counting two.
            XCTAssertLessThan(try XCTUnwrap(persona.tone(.chinese)).speaker.count, 50, persona.id)
        }
        let sweet = try XCTUnwrap(catalog["coquettish"])
        XCTAssertEqual(sweet.prosody, VoiceProsody(speed: 1.05, pitchSteps: 1))
        XCTAssertEqual(sweet.voices[.qwen], StyledVoice(model: QwenSpeechSynthesizer.styledModel, voice: "anyuqing_v3.1"))
        XCTAssertEqual(sweet.voices[.minimax]?.model, MiniMaxSpeechSynthesizer.defaultModel, "no model in the file means the vendor default")
        for language in [VoiceLanguage.chinese, .japanese, .english] {
            XCTAssertNotNil(sweet.tone(language)); XCTAssertNotNil(sweet.wordings[language]); XCTAssertNotNil(sweet.previewLine(language))
        }
        XCTAssertNil(sweet.tone(.korean)); XCTAssertNil(sweet.previewLine(.korean))
        XCTAssertNil(catalog[nil]); XCTAssertNil(catalog["girlNextDoor"]); XCTAssertNil(catalog[" "])
    }

    func testDeliveryUsesTheBoundVoiceOnlyForChineseAndNotOnQwenIntl() throws {
        let sultry = try XCTUnwrap(PersonaLibraryLoader.bundled()["sultry"])
        let qwen = sultry.delivery(for: .qwen, language: .chinese)
        XCTAssertEqual(qwen.voice?.voice, "anruorou_v3.1")
        XCTAssertEqual(qwen.persona?.speaker, sultry.tones[.chinese]?.speaker)
        XCTAssertEqual(qwen.prosody, VoiceProsody(speed: 0.9, pitchSteps: -1))
        XCTAssertNil(sultry.delivery(for: .qwen, language: .chinese, qwenUseIntl: true).voice, "persona voices were verified on the Beijing endpoint only")
        let japanese = sultry.delivery(for: .minimax, language: .japanese)
        XCTAssertNil(japanese.voice, "the bound voices speak Chinese")
        XCTAssertEqual(japanese.persona?.cue.hasPrefix("次の文章を"), true)
        XCTAssertNil(sultry.delivery(for: .gemini, language: .korean).persona, "no note in a language the file does not write")
        // A Chinese-only persona still rewords an English summary (the editor fixes the language) but sends no delivery note.
        let huola = try XCTUnwrap(PersonaLibraryLoader.bundled()["huola"])
        XCTAssertEqual(huola.wording(.english), huola.wording(.chinese))
        XCTAssertNil(huola.delivery(for: .openai, language: .english).persona)
    }

    func testUserFolderIsSeededOnceAndUserEditsWin() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriPersonas-\(UUID())")
        defer { try? FileManager.default.removeItem(at: directory) }
        var loaded = PersonaLibraryLoader.load(directory: directory)
        XCTAssertEqual(loaded.catalog.personas.count, 5); XCTAssertTrue(loaded.failures.isEmpty)
        // Edit one, add one, break one: the edit wins, the addition sorts after the built-ins, the broken file is reported.
        let sweet = directory.appendingPathComponent("coquettish.md")
        try String(decoding: Data(contentsOf: sweet), as: UTF8.self).replacingOccurrences(of: "name: 清甜", with: "name: 甜一点").write(to: sweet, atomically: true, encoding: .utf8)
        try "---\nname: 自定义\nvoices:\n  minimax: my_voice\n---\n## 口吻\n随便。\n## 示例\n- 好了。\n".write(to: directory.appendingPathComponent("zz-custom.md"), atomically: true, encoding: .utf8)
        try "no frontmatter".write(to: directory.appendingPathComponent("broken.md"), atomically: true, encoding: .utf8)
        loaded = PersonaLibraryLoader.load(directory: directory)
        XCTAssertEqual(loaded.catalog["coquettish"]?.name, "甜一点", "the seeded copy is not overwritten on reload")
        XCTAssertEqual(loaded.catalog.personas.last?.id, "zz-custom")
        XCTAssertEqual(loaded.catalog["zz-custom"]?.voices[.minimax]?.voice, "my_voice")
        XCTAssertEqual(loaded.failures["broken"] as? Persona.ParseFailure, .missingFrontmatter)
    }

    func testParseRejectsUnknownProviderAndMissingName() {
        XCTAssertThrowsError(try Persona.parse("---\ndescription: x\n---\n", id: "x")) { XCTAssertEqual($0 as? Persona.ParseFailure, .missingName) }
        XCTAssertThrowsError(try Persona.parse("---\nname: x\nvoices:\n  tencent: v\n---\n", id: "x")) { XCTAssertEqual($0 as? Persona.ParseFailure, .unknownProvider("tencent")) }
        let tolerant = try? Persona.parse("---\nname: x\nfuture_key: 1\nspeed: 9\n---\n## 未来段落\n忽略\n## 声线 EN\nbrisk | A brisk voice.\n", id: "x")
        XCTAssertEqual(tolerant?.prosody.speed, 2, "speed is clamped")
        XCTAssertEqual(tolerant?.tone(.english)?.speaker, "A brisk voice.")
    }
}
