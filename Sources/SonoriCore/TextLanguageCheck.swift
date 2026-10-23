import Foundation
import NaturalLanguage
import OSLog

/// A shared check for model output and the final Japanese voice payload.
/// Recognition uses a copy; the text sent to speech synthesis is never rewritten.
public enum TextLanguageCheck {
    public static func accepts(_ text: String, language: ReadingLanguage) -> Bool {
        if language == .original { return true }
        let detected = NLLanguageRecognizer.dominantLanguage(for: text)
        if detected?.rawValue.hasPrefix(language.rawValue) == true { return true }

        var proseLanguage: NLLanguage?
        // Names/initialisms and versions can outweigh Japanese grammar in short reports.
        // Keep lowercase English prose and require hiragana: a Chinese sentence, an
        // English sentence with a katakana label, or ambiguous Han-only text must not
        // become Japanese merely because it was requested. Never constrain the detector.
        if language == .ja, text.unicodeScalars.contains(where: { (0x3041...0x3096).contains($0.value) }) {
            let prose = text.replacingOccurrences(
                of: #"\b(?:[A-Z][A-Za-z0-9_.+/-]*|[0-9][A-Za-z0-9_.+/-]*)\b"#,
                with: " ", options: .regularExpression)
            if prose != text { proseLanguage = NLLanguageRecognizer.dominantLanguage(for: prose) }
        }
        let accepted = language == .ja && proseLanguage == .japanese
        // Only detector codes and the decision: no model output, prompt, key or identity.
        Logger(subsystem: "Sonori", category: "TextLanguage").info(
            "target=\(language.rawValue, privacy: .public) detected=\(detected?.rawValue ?? "unknown", privacy: .public) prose=\(proseLanguage?.rawValue ?? "unchecked", privacy: .public) accepted=\(accepted, privacy: .public)")
        return accepted
    }
}
