import SwiftUI

/// Display metadata only; source identity and persistence remain in SonoriCore.
struct PlatformInfo {
    enum SpeakerKind: String { case bot = "Bot", session = "会话" }
    let source: String
    let name: String
    let symbol: String
    let color: Color
    let speakerKind: SpeakerKind
    let isShortLived: Bool

    static let all: [PlatformInfo] = [
        .init(source: "claude-code", name: "Claude Code", symbol: "asterisk", color: .orange, speakerKind: .session, isShortLived: true),
        .init(source: "zcode", name: "ZCode", symbol: "terminal", color: .primary, speakerKind: .session, isShortLived: true),
        .init(source: "deepseek-harness", name: "DeepSeek Harness", symbol: "terminal", color: .blue, speakerKind: .session, isShortLived: true),
        .init(source: "grok-bot-cache", name: "Grok Bot", symbol: "sparkles", color: .purple, speakerKind: .bot, isShortLived: false),
        .init(source: "opencode", name: "OpenCode", symbol: "terminal", color: .blue, speakerKind: .session, isShortLived: true),
        .init(source: "codex", name: "Codex", symbol: "terminal", color: .blue, speakerKind: .session, isShortLived: true),
        .init(source: "cursor", name: "Cursor", symbol: "cursorarrow", color: .orange, speakerKind: .session, isShortLived: true),
        .init(source: "grok-build", name: "Grok Build", symbol: "hammer", color: .indigo, speakerKind: .session, isShortLived: true),
        .init(source: "antigravity", name: "Antigravity CLI", symbol: "paperplane", color: .teal, speakerKind: .session, isShortLived: true),
        .init(source: "yobiru", name: "Yobiru", symbol: "antenna.radiowaves.left.and.right", color: .green, speakerKind: .bot, isShortLived: false)
    ]
    static func info(for source: String) -> PlatformInfo {
        all.first { $0.source == source } ?? .init(source: source, name: "其他平台", symbol: "app.dashed", color: .secondary, speakerKind: .bot, isShortLived: false)
    }
}

struct PlatformBadge: View {
    let source: String
    var size: CGFloat = Theme.Size.tile
    var body: some View {
        let platform = PlatformInfo.info(for: source)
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
