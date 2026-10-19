import SwiftUI

/// A Form disclosure triangle reports AXPress but never expands, so VoiceOver could not
/// open「选择音色」or any「高级」group (#168). The accessibility action toggles the same state.
struct SonoriDisclosure<Label: View, Content: View>: View {
    private let external: Binding<Bool>?
    private let content: () -> Content
    private let label: () -> Label
    @State private var expanded = false

    init(isExpanded: Binding<Bool>? = nil, @ViewBuilder content: @escaping () -> Content, @ViewBuilder label: @escaping () -> Label) {
        external = isExpanded; self.content = content; self.label = label
    }
    var body: some View {
        let binding = external ?? $expanded
        DisclosureGroup(isExpanded: binding, content: content, label: label)
            .accessibilityAction { binding.wrappedValue.toggle() }
    }
}

extension SonoriDisclosure where Label == Text {
    init(_ title: String, isExpanded: Binding<Bool>? = nil, @ViewBuilder content: @escaping () -> Content) {
        self.init(isExpanded: isExpanded, content: content) { Text(title) }
    }
}
