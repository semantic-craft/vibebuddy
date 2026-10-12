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
            .background(PearlAppearance.surface, in: RoundedRectangle(cornerRadius: 12))
            .overlay {
                RoundedRectangle(cornerRadius: 12)
                    .strokeBorder(highlighted ? Color.accentColor : Color.primary.opacity(contrast == .increased ? 0.5 : 0.12), lineWidth: highlighted ? 1.5 : 1)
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
        VStack(alignment: .leading, spacing: 6) {
            Text(title).font(.title2.weight(.semibold))
            Text(subtitle).font(.callout).foregroundStyle(.secondary)
        }.frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct PearlEmptyState: View {
    let title: String
    let symbol: String
    let detail: String
    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: symbol).font(.title2).foregroundStyle(.tint).accessibilityHidden(true)
            Text(title).font(.headline)
            Text(detail).font(.callout).foregroundStyle(.secondary).multilineTextAlignment(.center)
        }.padding(24).frame(maxWidth: .infinity)
    }
}
