import SwiftUI

// Semantic surfaces keep Pearl legible in dark mode and increased contrast.
enum PearlAppearance {
    static let canvas = Color(nsColor: .windowBackgroundColor)
    static let surface = Color(nsColor: .controlBackgroundColor)
}

private struct PearlCard: ViewModifier {
    @Environment(\.colorSchemeContrast) private var contrast
    var highlighted: Bool
    func body(content: Content) -> some View {
        content
            .background(PearlAppearance.surface, in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous)
                    .strokeBorder(highlighted ? Color.accentColor : Color.primary.opacity(contrast == .increased ? Theme.Opacity.contrastBorder : Theme.Opacity.border), lineWidth: highlighted ? Theme.Size.highlightedStroke : Theme.Size.stroke)
            }
    }
}

extension View {
    func pearlCard(highlighted: Bool = false) -> some View {
        modifier(PearlCard(highlighted: highlighted))
    }
}

struct PearlHeading: View {
    let title: String
    let subtitle: String
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.sm) {
            Text(title).font(Theme.Font.title.weight(.semibold))
            Text(subtitle).font(Theme.Font.body).foregroundStyle(.secondary)
        }.frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct PearlEmptyState: View {
    let title: String
    let symbol: String
    let detail: String
    var body: some View {
        VStack(spacing: Theme.Space.md) {
            Image(systemName: symbol).font(Theme.Font.title).foregroundStyle(.tint).accessibilityHidden(true)
            Text(title).font(Theme.Font.headline)
            Text(detail).font(Theme.Font.body).foregroundStyle(.secondary).multilineTextAlignment(.center)
        }.padding(Theme.Space.xxl).frame(maxWidth: .infinity)
    }
}
