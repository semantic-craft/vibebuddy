import SwiftUI

struct SonoriRowAction: Identifiable {
    let id: String
    let title: String
    let symbol: String
    var enabled = true
    let perform: () -> Void
}

/// Keeps trailing actions in the keyboard traversal even while visually quiet.
struct SonoriActionRow<Content: View>: View {
    let identifier: String
    let title: String
    var selected = false
    var value = ""
    let activate: () -> Void
    var actions: [SonoriRowAction] = []
    /// The enclosing List draws selection (sidebar); skip our checkmark and fill.
    var listSelection = false
    @ViewBuilder var content: Content
    @State private var hovered = false
    @State private var focusedActions: Set<String> = []
    @FocusState private var focused: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private var showsActions: Bool { hovered || focused || !focusedActions.isEmpty }

    var body: some View {
        SonoriRow {
            Button(action: activate) {
                HStack(spacing: Theme.Space.sm) {
                    content
                    if selected && !listSelection { Image(systemName: "checkmark").accessibilityHidden(true) }
                }
                    .frame(maxWidth: .infinity, minHeight: Theme.Size.row, alignment: .leading)
                    .contentShape(Rectangle())
                    .accessibilityElement(children: .combine)
            }
            .buttonStyle(SonoriRowStyle(selected: selected && !listSelection))
            .focused($focused)
            .accessibilityLabel(title)
            .accessibilityValue([selected ? "已选择" : "未选择", value].filter { !$0.isEmpty }.joined(separator: "，"))
            .accessibilityIdentifier(AXID.child(identifier, "select"))
            ForEach(actions) { action in
                IconButton(title: action.title, symbol: action.symbol, identifier: action.id, onFocusChange: { value in
                    if value { focusedActions.insert(action.id) } else { focusedActions.remove(action.id) }
                }, action: action.perform)
                    .disabled(!action.enabled)
                    .opacity(showsActions ? Theme.Opacity.visible : Theme.Opacity.hidden)
                    .allowsHitTesting(showsActions)
            }
        }
        .font(Theme.Font.body).controlSize(.regular)
        .onHover { hovered = $0 }
        .animation(Theme.Motion.or(Theme.Motion.fast, reduce: reduceMotion), value: showsActions)
        .accessibilityElement(children: .contain).accessibilityIdentifier(identifier)
    }
}

struct SonoriTextFieldStyle: TextFieldStyle {
    @Environment(\.colorSchemeContrast) private var contrast
    func _body(configuration: TextField<Self._Label>) -> some View {
        configuration.textFieldStyle(.plain)
            .font(Theme.Font.body)
            .padding(.horizontal, Theme.Space.sm)
            .frame(minHeight: Theme.Size.hitMin)
            .background(Theme.Surface.card, in: RoundedRectangle(cornerRadius: Theme.Radius.base, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: Theme.Radius.base, style: .continuous)
                    .strokeBorder(Color.primary.opacity(contrast == .increased ? Theme.Opacity.contrastBorder : Theme.Opacity.border), lineWidth: Theme.Size.stroke)
                    .allowsHitTesting(false)
            }
    }
}
