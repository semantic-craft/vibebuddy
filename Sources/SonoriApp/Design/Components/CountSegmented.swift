import SwiftUI

/// A segmented track with a raised pill and a count after each label, which the native
/// segmented picker cannot show. Arrow keys move between segments.
struct CountSegmented<ID: Hashable>: View {
    struct Item {
        let id: ID
        let title: String
        let count: Int
        /// Spoken after the title, e.g. "1 项需要注意"; empty hides it.
        var spokenCount = ""
        let identifier: String
    }
    /// `.attention` shows an orange badge only when the count is above zero; `.plain` always shows a quiet number.
    enum CountStyle { case attention, plain }

    @Environment(\.colorScheme) private var colorScheme
    @Binding var selection: ID
    let items: [Item]
    var countStyle = CountStyle.attention
    let label: String
    let identifier: String

    var body: some View {
        HStack(spacing: Theme.Space.none) {
            ForEach(items, id: \.id) { item in
                let picked = selection == item.id
                Button { selection = item.id } label: {
                    HStack(spacing: Theme.Space.xs + Theme.Space.xxs) {
                        Text(item.title).fontWeight(picked ? .medium : .regular)
                        count(item.count)
                    }
                    .padding(.horizontal, Theme.Space.sm)
                    .frame(maxWidth: .infinity, minHeight: Theme.Size.hitMin)
                    .background {
                        if picked {
                            RoundedRectangle(cornerRadius: Theme.Radius.base, style: .continuous)
                                .fill(colorScheme == .dark ? Color.primary.opacity(Theme.Opacity.selected) : Theme.Surface.card)
                                .overlay {
                                    RoundedRectangle(cornerRadius: Theme.Radius.base, style: .continuous)
                                        .strokeBorder(Color.primary.opacity(Theme.Opacity.border), lineWidth: Theme.Size.stroke)
                                }
                        }
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .onMoveCommand { direction in move(direction) }
                .accessibilityLabel(item.title + (item.spokenCount.isEmpty ? "" : "，" + item.spokenCount))
                .accessibilityAddTraits(picked ? .isSelected : [])
                .accessibilityIdentifier(item.identifier)
            }
        }
        .padding(Theme.Space.xxs)
        .background(Color.primary.opacity(Theme.Opacity.hover), in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
        .accessibilityElement(children: .contain).accessibilityLabel(label)
        .accessibilityIdentifier(identifier)
    }

    @ViewBuilder private func count(_ n: Int) -> some View {
        switch countStyle {
        case .attention where n > 0:
            Text("\(n)").font(Theme.Font.meta).monospacedDigit().foregroundStyle(Theme.Surface.caution)
                .padding(.horizontal, Theme.Space.xs + Theme.Space.xxs)
                .background(Capsule().fill(Theme.Surface.caution.opacity(Theme.Opacity.selected)))
        case .plain:
            Text("\(n)").monospacedDigit().foregroundStyle(.secondary)
        default:
            EmptyView()
        }
    }

    private func move(_ direction: MoveCommandDirection) {
        guard let index = items.firstIndex(where: { $0.id == selection }) else { return }
        switch direction {
        case .left: selection = items[(index + items.count - 1) % items.count].id
        case .right: selection = items[(index + 1) % items.count].id
        default: break
        }
    }
}
