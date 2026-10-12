import SwiftUI

struct IconButton: View {
    let title: String
    let symbol: String
    let identifier: String
    let action: () -> Void
    var body: some View {
        Button(action: action) { Image(systemName: symbol).font(Theme.Font.icon).hitArea() }
            .buttonStyle(SonoriRowStyle())
            .accessibilityLabel(title).accessibilityIdentifier(identifier).help(title)
    }
}
