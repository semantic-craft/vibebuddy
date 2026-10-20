import Foundation
import SonoriAudio

/// One speaking persona (AgentVibes' "personality"), read from a Markdown file: who is talking,
/// how summaries are worded, which vendor voice carries it, and its prosody. The file is the
/// product surface — users edit or add personas in `~/Library/Application Support/Sonori/personalities`.
///
/// ```
/// ---
/// name: 清甜
/// description: 清甜轻快，带一点小俏皮
/// speed: 1.05
/// pitch: 1
/// voices:
///   minimax: diadia_xuemei
///   qwen: anyuqing_v3.1 @ qwen-audio-3.1-tts-flash
/// ---
/// ## 声线            ← tone | speaker, the vendor delivery note (Chinese)
/// ## 声线 ja          ← the same for Japanese; a note in another language reads as a language switch, so no fallback
/// ## 口吻            ← summary wording for the editor prompt (Chinese; other languages fall back to it)
/// ## 口吻 en
/// ## 示例            ← preview lines, one per bullet
/// ## 开场            ← lines spoken when the agent takes a prompt, one per bullet (also per language)
/// ```
public struct Persona: Identifiable, Equatable, Sendable {
    public struct Tone: Equatable, Sendable {
        public var tone: String
        public var speaker: String
        public init(tone: String, speaker: String) { self.tone = tone; self.speaker = speaker }
    }
    /// The file's stem; stored on `VoiceProfile.style` and `InboxSnapshot.persona`.
    public let id: String
    public var name: String
    public var description: String
    public var tones: [VoiceLanguage: Tone] = [:]
    public var wordings: [VoiceLanguage: String] = [:]
    public var examples: [VoiceLanguage: [String]] = [:]
    /// What the speaker says when the agent takes a prompt, per language; see `TurnOpening`.
    public var openings: [VoiceLanguage: [String]] = [:]
    /// Voices that already carry the persona, per vendor. Verified for Chinese on the vendors'
    /// China endpoints only, so they apply to Chinese reads and not to Qwen's Singapore region.
    public var voices: [VoiceProvider: StyledVoice] = [:]
    public var prosody = VoiceProsody.neutral

    public init(id: String, name: String, description: String = "") {
        self.id = id; self.name = name; self.description = description
    }

    /// Summary wording for the spoken language; Chinese is the fallback because the editor
    /// prompt already fixes the output language.
    public func wording(_ language: VoiceLanguage) -> String? { wordings[language] ?? wordings[.chinese] }
    /// A preview line already worded in the persona, or nil when the language has none.
    public func previewLine(_ language: VoiceLanguage) -> String? { examples[language]?.first }
    public func tone(_ language: VoiceLanguage) -> VoicePersona? {
        tones[language].map { VoicePersona(tone: $0.tone, speaker: $0.speaker, language: language) }
    }
    /// What the synthesizer gets for this vendor and language.
    public func delivery(for provider: VoiceProvider, language: VoiceLanguage, qwenUseIntl: Bool = false) -> SpeechDelivery {
        let voice = language == .chinese && !(provider == .qwen && qwenUseIntl) ? voices[provider] : nil
        return SpeechDelivery(persona: tone(language), voice: voice, prosody: prosody)
    }

    public enum ParseFailure: Error, Equatable { case missingFrontmatter, missingName, badVoice(String), unknownProvider(String) }

    /// Parses one persona file. Unknown keys and sections are ignored so a file written for a
    /// newer Sonori still loads.
    public static func parse(_ text: String, id: String) throws -> Persona {
        var lines = text.split(separator: "\n", omittingEmptySubsequences: false).map { String($0).trimmingCharacters(in: .init(charactersIn: "\r")) }
        guard lines.first?.trimmingCharacters(in: .whitespaces) == "---", let end = lines.dropFirst().firstIndex(where: { $0.trimmingCharacters(in: .whitespaces) == "---" }) else { throw ParseFailure.missingFrontmatter }
        let front = Array(lines[1..<end]); lines = Array(lines[(end + 1)...])
        var name = "", description = ""
        var speed = 1.0, pitch = 0
        var voices: [VoiceProvider: StyledVoice] = [:]
        var inVoices = false
        for raw in front {
            if raw.trimmingCharacters(in: .whitespaces).isEmpty { continue }
            let indented = raw.hasPrefix(" ") || raw.hasPrefix("\t")
            let line = raw.trimmingCharacters(in: .whitespaces)
            guard let colon = line.firstIndex(of: ":") else { continue }
            let key = line[..<colon].trimmingCharacters(in: .whitespaces)
            let value = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
            if inVoices && indented {
                guard let provider = VoiceProvider(rawValue: key) else { throw ParseFailure.unknownProvider(key) }
                let parts = value.split(separator: "@", maxSplits: 1).map { $0.trimmingCharacters(in: .whitespaces) }
                guard let voice = parts.first, !voice.isEmpty else { throw ParseFailure.badVoice(key) }
                let model = parts.count > 1 ? parts[1] : (SpeechSynthesis.support(provider)?.defaultModel ?? "")
                voices[provider] = StyledVoice(model: model, voice: voice)
                continue
            }
            inVoices = false
            switch key {
            case "name": name = value
            case "description": description = value
            case "speed": speed = Double(value) ?? speed
            case "pitch": pitch = Int(value) ?? pitch
            case "voices": inVoices = true
            default: break
            }
        }
        guard !name.isEmpty else { throw ParseFailure.missingName }
        var persona = Persona(id: id, name: name, description: description)
        persona.voices = voices
        persona.prosody = VoiceProsody(speed: min(2, max(0.5, speed)), pitchSteps: min(12, max(-12, pitch)))
        // Sections: "## 声线", "## 口吻", "## 示例", "## 开场", each with an optional language code suffix.
        var section: (kind: String, language: VoiceLanguage)?
        var body: [String] = []
        func flush() {
            guard let section else { return }
            let content = body.map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            switch section.kind {
            case "声线":
                let parts = content.joined(separator: " ").split(separator: "|", maxSplits: 1).map { $0.trimmingCharacters(in: .whitespaces) }
                if let tone = parts.first, !tone.isEmpty { persona.tones[section.language] = Tone(tone: tone, speaker: parts.count > 1 ? parts[1] : tone) }
            case "口吻":
                let text = content.joined(separator: "\n")
                if !text.isEmpty { persona.wordings[section.language] = text }
            case "示例", "开场":
                let items = content.compactMap { line -> String? in
                    guard line.hasPrefix("-") || line.hasPrefix("*") else { return nil }
                    let item = line.dropFirst().trimmingCharacters(in: .whitespaces)
                    return item.isEmpty ? nil : item
                }
                if !items.isEmpty {
                    if section.kind == "示例" { persona.examples[section.language] = items } else { persona.openings[section.language] = items }
                }
            default: break
            }
        }
        for line in lines {
            if line.hasPrefix("## ") {
                flush(); body = []
                let parts = line.dropFirst(3).trimmingCharacters(in: .whitespaces).split(separator: " ", maxSplits: 1).map(String.init)
                let language = parts.count > 1 ? VoiceLanguage(rawValue: parts[1].lowercased()) ?? .chinese : .chinese
                section = (parts[0], language)
            } else if section != nil { body.append(line) }
        }
        flush()
        return persona
    }
}

/// The personas a process knows, in display order; `nil` / unknown ids read plainly.
public struct PersonaCatalog: Sendable, Equatable {
    public var personas: [Persona]
    public init(personas: [Persona] = []) { self.personas = personas }
    public subscript(id: String?) -> Persona? {
        guard let id = id?.trimmingCharacters(in: .whitespacesAndNewlines), !id.isEmpty else { return nil }
        return personas.first { $0.id == id }
    }
    public static let empty = PersonaCatalog()
}

public enum PersonaLibraryLoader {
    /// The persona files shipped with Sonori, parsed from the module bundle.
    public static func bundledFiles() -> [URL] {
        (Bundle.module.urls(forResourcesWithExtension: "md", subdirectory: "Personas") ?? []).sorted { $0.lastPathComponent < $1.lastPathComponent }
    }
    /// The display order of the built-ins; user files follow alphabetically.
    static let builtInOrder = ["serious", "coquettish", "sultry", "sajiao", "huola"]

    /// Copies every bundled persona the user folder lacks (so the files are editable), then
    /// loads the folder. A file that fails to parse is reported, never silently dropped.
    public static func load(directory: URL) -> (catalog: PersonaCatalog, failures: [String: Error]) {
        let manager = FileManager.default
        try? manager.createDirectory(at: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        for file in bundledFiles() {
            let target = directory.appendingPathComponent(file.lastPathComponent)
            if !manager.fileExists(atPath: target.path) { try? manager.copyItem(at: file, to: target) }
        }
        let files = ((try? manager.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil)) ?? [])
            .filter { $0.pathExtension == "md" && !$0.lastPathComponent.hasPrefix(".") }
        return catalog(from: files)
    }
    /// Only the bundled personas (tests, and the App before its folder is configured).
    public static func bundled() -> PersonaCatalog { catalog(from: bundledFiles()).catalog }

    static func catalog(from files: [URL]) -> (catalog: PersonaCatalog, failures: [String: Error]) {
        var personas: [Persona] = [], failures: [String: Error] = [:]
        for file in files {
            let id = file.deletingPathExtension().lastPathComponent
            do { personas.append(try Persona.parse(String(decoding: try Data(contentsOf: file), as: UTF8.self), id: id)) }
            catch { failures[id] = error }
        }
        personas.sort { a, b in
            let ia = builtInOrder.firstIndex(of: a.id) ?? Int.max, ib = builtInOrder.firstIndex(of: b.id) ?? Int.max
            return ia != ib ? ia < ib : a.id < b.id
        }
        return (PersonaCatalog(personas: personas), failures)
    }
}
