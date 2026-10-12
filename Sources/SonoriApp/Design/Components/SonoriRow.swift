import SwiftUI

struct SonoriRow<Content: View>: View {
    @ViewBuilder var content: Content
    var body: some View {
        HStack(spacing: Theme.Space.sm) { content }
            .padding(.horizontal, Theme.Space.sm)
            .frame(minHeight: Theme.Size.row, alignment: .leading)
            .contentShape(Rectangle())
    }
}

/// A native Button supplies keyboard activation and focus; this style only draws feedback.
struct SonoriRowStyle: ButtonStyle {
    var selected = false
    func makeBody(configuration: Configuration) -> some View {
        Feedback(configuration: configuration, selected: selected)
    }
    private struct Feedback: View {
        let configuration: ButtonStyle.Configuration
        let selected: Bool
        @State private var hovered = false
        @Environment(\.isEnabled) private var enabled
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        @Environment(\.colorSchemeContrast) private var contrast
        var body: some View {
            configuration.label
                .foregroundStyle(selected ? Color.accentColor : Color.primary)
                .background((selected ? Color.accentColor : Color.primary).opacity(
                    configuration.isPressed ? Theme.Opacity.pressed : selected ? Theme.Opacity.selected : hovered ? Theme.Opacity.hover : Theme.Opacity.hidden
                ), in: RoundedRectangle(cornerRadius: Theme.Radius.base, style: .continuous))
                .overlay {
                    RoundedRectangle(cornerRadius: Theme.Radius.base, style: .continuous)
                        .strokeBorder(Color.primary.opacity(hovered ? (contrast == .increased ? Theme.Opacity.contrastBorder : Theme.Opacity.border) : Theme.Opacity.hidden), lineWidth: Theme.Size.stroke)
                }
                .opacity(enabled ? Theme.Opacity.visible : Theme.Opacity.disabled)
                .onHover { hovered = $0 }
                .animation(Theme.Motion.or(Theme.Motion.fast, reduce: reduceMotion), value: hovered)
                .animation(Theme.Motion.or(Theme.Motion.fast, reduce: reduceMotion), value: configuration.isPressed)
                .animation(Theme.Motion.or(Theme.Motion.normal, reduce: reduceMotion), value: selected)
        }
    }
}
