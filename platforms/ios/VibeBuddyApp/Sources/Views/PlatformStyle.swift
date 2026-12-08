import SwiftUI

enum PlatformVisual {
    static func symbol(for platform: String) -> String {
        switch platform.lowercased() {
        case "codex":
            return "terminal.fill"
        case "antigravity":
            return "sparkles"
        case "claude-code", "claude":
            return "cpu.fill"
        case "deepseek-harness", "deepseek":
            return "waveform.path.ecg"
        case "grok-bot", "grok":
            return "bolt.fill"
        case "herdr":
            return "antenna.radiowaves.left.and.right"
        default:
            return "waveform"
        }
    }

    static func tint(for platform: String) -> Color {
        switch platform.lowercased() {
        case "codex":
            return Color(red: 0.16, green: 0.56, blue: 0.96)
        case "antigravity":
            return Color(red: 0.55, green: 0.36, blue: 0.96)
        case "claude-code", "claude":
            return Color(red: 0.86, green: 0.48, blue: 0.22)
        case "deepseek-harness", "deepseek":
            return Color(red: 0.14, green: 0.68, blue: 0.72)
        case "grok-bot", "grok":
            return Color(red: 0.24, green: 0.70, blue: 0.44)
        case "herdr":
            return Color(red: 0.85, green: 0.34, blue: 0.54)
        default:
            return .accentColor
        }
    }

    static func formattedDuration(_ seconds: TimeInterval) -> String {
        guard seconds.isFinite, seconds >= 0 else { return "0:00" }
        let rounded = Int(seconds.rounded(.down))
        let minutes = rounded / 60
        let remaining = rounded % 60
        return String(format: "%d:%02d", minutes, remaining)
    }

    static func relativeTimestamp(from date: Date, relativeTo now: Date = Date()) -> String {
        let formatter = RelativeDateTimeFormatter()
        formatter.unitsStyle = .abbreviated
        return formatter.localizedString(for: date, relativeTo: now)
    }
}
