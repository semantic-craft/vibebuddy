import SwiftUI

struct IconButton: View {
    let title: String
    let symbol: String
    let identifier: String
    var onFocusChange: (Bool) -> Void = { _ in }
    @FocusState private var focused: Bool
    let action: () -> Void
    var body: some View {
        Button(action: action) { Image(systemName: symbol).font(Theme.Font.icon).hitArea() }
            .buttonStyle(SonoriRowStyle())
            .focused($focused)
            .onChange(of: focused) { _, value in onFocusChange(value) }
            .accessibilityLabel(title).accessibilityIdentifier(identifier).help(title)
    }
}
