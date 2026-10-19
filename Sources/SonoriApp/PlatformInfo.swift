import SonoriCore
import SwiftUI

/// Icon and colour only; every other platform fact lives in `SonoriCore.Platform`.
extension Platform {
    var symbol: String {
        switch id {
        case "claude-code": "asterisk"
        case "zcode", "deepseek-harness", "opencode", "codex": "terminal"
        case "grok-bot-cache": "sparkles"
        case "cursor": "cursorarrow"
        case "grok-build": "hammer"
        case "antigravity": "paperplane"
        case "yobiru": "antenna.radiowaves.left.and.right"
        default: "app.dashed"
        }
    }
    var color: Color {
        switch id {
        case "claude-code", "cursor": .orange
        case "zcode": .primary
        case "deepseek-harness", "opencode", "codex": .blue
        case "grok-bot-cache": .purple
        case "grok-build": .indigo
        case "antigravity": .teal
        case "yobiru": .green
        default: .secondary
        }
    }
    /// The known platform, else a long-lived 「其他平台」 placeholder for display.
    static func display(_ id: String) -> Platform {
        named(id) ?? Platform(id: id, name: "其他平台", transport: .file, requiresOptIn: false, isShortLived: false, speakerPolicy: .platform)
    }
}

struct PlatformBadge: View {
    let source: String
    var size: CGFloat = Theme.Size.tile
    var body: some View {
        let platform = Platform.display(source)
        BrandTile(mark: .platform(source), size: size)
            .accessibilityElement().accessibilityLabel(platform.name)
            .help(platform.name)
    }
}

/// Sidebar two-line row: fixed tile column, name over status, count centred on the block.
struct SidebarEntry<Status: View>: View {
    let mark: BrandMark
    let title: String
    let count: Int?
    @ViewBuilder var status: Status
    var body: some View {
        HStack(alignment: .center, spacing: Theme.Space.md) {
            BrandTile(mark: mark)
            VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                Text(title).font(Theme.Font.rowTitle).lineLimit(1)
                status.font(Theme.Font.meta).foregroundStyle(.secondary).lineLimit(1)
            }.layoutPriority(1) // the name must never give way to the count
            Spacer(minLength: Theme.Space.sm)
            if let count {
                Text("\(count)").font(Theme.Font.meta).monospacedDigit().foregroundStyle(.secondary)
                    .accessibilityLabel("\(count) 位说话者")
            }
        }.frame(minHeight: Theme.Size.sidebarRow)
    }
}

struct StatusDot: View {
    let color: Color
    var body: some View {
        Circle().fill(color).frame(width: Theme.Size.statusDot, height: Theme.Size.statusDot).accessibilityHidden(true)
    }
}
