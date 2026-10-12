import SwiftUI

/// The app's Chinese UI must not inherit an English host's relative-time units.
struct RelativeTimeLabel: View {
    let date: Date
    let identifier: String

    static func text(for date: Date, relativeTo now: Date) -> String {
        let formatter = RelativeDateTimeFormatter()
        formatter.locale = Locale(identifier: "zh-Hans")
        formatter.unitsStyle = .full
        return formatter.localizedString(for: date, relativeTo: now)
    }

    var body: some View {
        TimelineView(.periodic(from: .now, by: Theme.Duration.relativeTimeRefresh)) { context in
            Text(Self.text(for: date, relativeTo: context.date))
                .accessibilityLabel(Self.text(for: date, relativeTo: context.date))
        }
        .accessibilityIdentifier(identifier)
    }
}
