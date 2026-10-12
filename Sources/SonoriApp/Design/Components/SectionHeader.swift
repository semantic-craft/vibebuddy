import SwiftUI

struct SectionHeader: View {
    let title: String
    var subtitle: String? = nil
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            Text(title).font(Theme.Font.section)
            if let subtitle { Text(subtitle).font(Theme.Font.body).foregroundStyle(.secondary) }
        }.frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
    }
}
