import Foundation

/// Short Chinese wording for a moment shown in settings rows (#317): 「10月20日 11:02」.
enum DateText {
    /// One shared formatter; a DateFormatter is safe to read from any thread.
    nonisolated(unsafe) private static let shortFormatter: DateFormatter = {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "zh_CN")
        formatter.dateFormat = "M月d日 HH:mm"
        return formatter
    }()
    static func short(_ date: Date) -> String { shortFormatter.string(from: date) }
}
