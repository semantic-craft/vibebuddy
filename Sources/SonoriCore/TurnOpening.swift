import Foundation
import SonoriAudio

/// The short line spoken when an agent takes a prompt (AgentVibes' acknowledgment). Sonori says
/// it itself, so it is instant and costs no model call; a persona's `## 开场` lines give it the
/// persona's tone, and the language follows what the speaker reads in.
public enum TurnOpening {
    static let defaults: [VoiceLanguage: String] = [
        .chinese: "收到，开始处理。",
        .english: "Got it, starting now.",
        .japanese: "了解しました。始めます。",
        .korean: "알겠습니다. 시작합니다."
    ]
    /// One of the persona's opening lines for the language (chosen by `seed`, so a turn keeps its
    /// line while consecutive turns vary), else the plain default. A persona with lines only in
    /// another language reads plainly: a line in the wrong language would be a language switch.
    public static func line(_ persona: Persona?, _ language: VoiceLanguage, seed: String) -> String {
        if let lines = persona?.openings[language], !lines.isEmpty {
            return lines[abs(seed.utf8.reduce(5381) { ($0 &* 33) &+ Int($1) }) % lines.count]
        }
        return defaults[language] ?? defaults[.chinese]!
    }
    /// The language the line is spoken in: the reading language when it names one, else the
    /// voice's own, else Chinese.
    public static func language(reading: ReadingSettings?, voiceLanguage: String) -> VoiceLanguage {
        switch reading?.language {
        case .zh?: return .chinese
        case .en?: return .english
        case .ja?: return .japanese
        case .ko?: return .korean
        default: return VoiceLanguage.allCases.first { voiceLanguage.lowercased().hasPrefix($0.rawValue) } ?? .chinese
        }
    }
}
