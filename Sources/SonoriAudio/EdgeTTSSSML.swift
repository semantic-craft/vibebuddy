import Foundation

public enum EdgeTTSSSML {
    public static func sanitizeText(_ text: String) -> String {
        var result = ""
        for scalar in text.unicodeScalars {
            let val = scalar.value
            if (val >= 0 && val <= 8) || (val >= 11 && val <= 12) || (val >= 14 && val <= 31) {
                result.append(" ")
            } else {
                result.append(Character(scalar))
            }
        }
        return result
    }

    public static func escapeXML(_ text: String) -> String {
        text
            .replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\"", with: "&quot;")
            .replacingOccurrences(of: "'", with: "&apos;")
    }

    public static func build(
        text: String,
        voice: String,
        rate: String = "+0%",
        pitch: String = "+0Hz",
        volume: String = "+0%"
    ) throws -> String {
        let sanitized = sanitizeText(text).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !sanitized.isEmpty else {
            throw SpeechSynthesisFailure.configuration
        }

        let voiceParts = voice.components(separatedBy: "-")
        let locale: String
        if voiceParts.count >= 2 {
            locale = voiceParts.prefix(2).joined(separator: "-")
        } else {
            locale = "zh-CN"
        }

        let escapedLocale = escapeXML(locale)
        let escapedVoice = escapeXML(voice)
        let escapedRate = escapeXML(rate)
        let escapedPitch = escapeXML(pitch)
        let escapedVolume = escapeXML(volume)
        let escapedText = escapeXML(sanitized)

        return "<speak version=\"1.0\" xmlns=\"http://www.w3.org/2001/10/synthesis\" xml:lang=\"\(escapedLocale)\"><voice name=\"\(escapedVoice)\"><prosody rate=\"\(escapedRate)\" pitch=\"\(escapedPitch)\" volume=\"\(escapedVolume)\">\(escapedText)</prosody></voice></speak>"
    }
}
