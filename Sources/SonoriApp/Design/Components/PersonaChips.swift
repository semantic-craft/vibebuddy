import SwiftUI
import SonoriCore

/// Wraps its children onto as many rows as the width needs (chips, tags).
struct ChipFlow: Layout {
    var spacing: CGFloat = Theme.Space.xs
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? .infinity
        var x: CGFloat = 0, y: CGFloat = 0, rowHeight: CGFloat = 0, maxX: CGFloat = 0
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x > 0, x + size.width > width { x = 0; y += rowHeight + spacing; rowHeight = 0 }
            x += size.width + spacing; rowHeight = max(rowHeight, size.height); maxX = max(maxX, x - spacing)
        }
        return CGSize(width: proposal.width ?? maxX, height: y + rowHeight)
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX, y = bounds.minY, rowHeight: CGFloat = 0
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x > bounds.minX, x + size.width > bounds.maxX { x = bounds.minX; y += rowHeight + spacing; rowHeight = 0 }
            subview.place(at: CGPoint(x: x, y: y), proposal: .unspecified)
            x += size.width + spacing; rowHeight = max(rowHeight, size.height)
        }
    }
}

/// One selectable capsule; the selection is a model value, never read back from the title.
struct Chip: View {
    let title: String
    /// A leading symbol for a transient state, such as 「停止」 while the chip's preview plays (#321).
    var symbol: String? = nil
    let selected: Bool
    let identifier: String
    let action: () -> Void
    @Environment(\.colorSchemeContrast) private var contrast
    var body: some View {
        Button(action: action) {
            HStack(spacing: Theme.Space.xs) {
                if let symbol { Image(systemName: symbol).font(Theme.Font.meta).accessibilityHidden(true) }
                Text(title).font(Theme.Font.meta).fontWeight(.medium).lineLimit(1)
            }
                .padding(.horizontal, Theme.Space.md).frame(minHeight: Theme.Size.hitMin)
                .foregroundStyle(selected ? Color.white : Color.primary)
                .background(selected ? Color.accentColor : Theme.Surface.card, in: Capsule())
                .overlay { Capsule().strokeBorder(Color.primary.opacity(selected ? Theme.Opacity.hidden : contrast == .increased ? Theme.Opacity.contrastBorder : Theme.Opacity.border), lineWidth: Theme.Size.stroke) }
                .contentShape(Capsule())
        }.buttonStyle(.plain)
            .accessibilityLabel(title).accessibilityAddTraits(selected ? [.isSelected] : [])
            .accessibilityValue(selected ? "已选择" : "未选择").accessibilityIdentifier(identifier)
    }
}

/// The persona chips: 「标准」 (or 「跟随全局」) first, then every persona the library knows.
/// `selection` is the persona id, "" for the first chip.
struct PersonaChips: View {
    let personas: [Persona]
    let selection: String
    let firstTitle: String
    let identifier: String
    let select: (String) -> Void
    var body: some View {
        ChipFlow {
            Chip(title: firstTitle, selected: selection.isEmpty, identifier: AXID.child(identifier, "none")) { select("") }
            ForEach(personas) { persona in
                Chip(title: persona.name, selected: selection == persona.id, identifier: AXID.child(identifier, persona.id)) { select(persona.id) }
            }
        }.accessibilityElement(children: .contain).accessibilityIdentifier(identifier)
    }
}
