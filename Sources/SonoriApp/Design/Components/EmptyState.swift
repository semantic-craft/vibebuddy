import SwiftUI

struct EmptyState<Action: View>: View {
    let title: String
    let symbol: String
    let detail: String
    let identifier: String
    @ViewBuilder var action: Action
    var body: some View {
        VStack(spacing: Theme.Space.sm) {
            Image(systemName: symbol).font(Theme.Font.section).foregroundStyle(.tint).accessibilityHidden(true)
            Text(title).font(Theme.Font.headline)
            Text(detail).font(Theme.Font.body).foregroundStyle(.secondary).multilineTextAlignment(.center)
            action
        }.padding(Theme.Space.xl).frame(maxWidth: .infinity)
            .accessibilityElement(children: .contain).accessibilityLabel(title).accessibilityIdentifier(identifier)
    }
}
