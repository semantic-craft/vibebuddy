import SwiftUI
import SonoriCore

/// The origin badge next to one field of the speaker's combination (#264, #320): 「来自〈预设〉」 on
/// the card surface, 「已单独改」 in the accent tint, 「跟随」 outlined; a choice made here shows nothing.
struct SourceBadge: View {
    let source: ComboSource
    var body: some View {
        if let title = Self.title(source) {
            Text(title).font(Theme.Font.meta).fontWeight(.medium).lineLimit(1)
                .padding(.horizontal, Theme.Space.sm).padding(.vertical, Theme.Space.xxs)
                .foregroundStyle(foreground)
                .background(background, in: Capsule())
                .overlay { Capsule().strokeBorder(Color.primary.opacity(border), lineWidth: Theme.Size.stroke) }
                .accessibilityLabel("来源：\(title)")
        }
    }
    /// The badge text, nil for a speaker's own choice.
    static func title(_ source: ComboSource) -> String? {
        switch source {
        case .preset(let name): "来自\(name)"
        case .edited: "已单独改"
        case .inherited: "跟随"
        case .custom: nil
        }
    }
    private var foreground: Color { source == .edited ? Color.accentColor : .secondary }
    private var background: Color {
        switch source {
        case .preset: Theme.Surface.card
        case .edited: Color.accentColor.opacity(Theme.Opacity.selected)
        case .inherited, .custom: .clear
        }
    }
    private var border: Double {
        switch source {
        case .preset, .inherited: Theme.Opacity.border
        case .edited, .custom: Theme.Opacity.hidden
        }
    }
}

/// A quick-preset card: the whole card is the button, pressed at 98 % (工单 #264).
struct PresetCardStyle: ButtonStyle {
    let selected: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(Theme.Space.sm)
            .background(Theme.Surface.card, in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous)
                    .strokeBorder(selected ? Color.accentColor : Color.primary.opacity(Theme.Opacity.border), lineWidth: selected ? Theme.Size.highlightedStroke : Theme.Size.stroke)
            }
            .scaleEffect(configuration.isPressed ? Theme.Motion.pressedScale : 1)
            .animation(Theme.Motion.or(Theme.Motion.fast, reduce: reduceMotion), value: configuration.isPressed)
            .contentShape(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
    }
}

/// A small accent capsule on a preset card: 「上次填入」.
struct CardTag: View {
    let title: String
    var body: some View {
        Text(title).font(Theme.Font.meta).fontWeight(.medium).lineLimit(1)
            .padding(.horizontal, Theme.Space.xs).padding(.vertical, Theme.Space.none)
            .foregroundStyle(Color.accentColor)
            .background(Color.accentColor.opacity(Theme.Opacity.selected), in: Capsule())
    }
}
