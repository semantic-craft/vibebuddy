import SwiftUI

// S6 surfaces share the sizes in DESIGN-TOKENS without changing other slices.
extension View {
    func lineupIconTarget() -> some View {
        font(.system(size: 16)).frame(minWidth: 28, minHeight: 28).contentShape(Rectangle())
    }
    func lineupRowSurface() -> some View { modifier(LineupRowSurface()) }
}

private struct LineupRowSurface: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.colorSchemeContrast) private var contrast
    @State private var hovered = false

    func body(content: Content) -> some View {
        content
            .padding(8)
            .frame(minHeight: 32)
            .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 8))
            .overlay {
                RoundedRectangle(cornerRadius: 8)
                    .strokeBorder(hovered || contrast == .increased ? Color.primary.opacity(0.5) : Color(nsColor: .separatorColor), lineWidth: 1)
                    .allowsHitTesting(false)
            }
            .contentShape(RoundedRectangle(cornerRadius: 8))
            .onHover { hovered = $0 }
            .animation(reduceMotion ? nil : .easeInOut(duration: 0.15), value: hovered)
    }
}
