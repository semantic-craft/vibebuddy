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
        .init(source: "grok-bot-cache", name: "Grok Bot", symbol: "sparkles", color: .purple, speakerKind: .bot, isShortLived: false),
        .init(source: "codex", name: "Codex", symbol: "terminal", color: .blue, speakerKind: .session, isShortLived: true),
        .init(source: "cursor", name: "Cursor", symbol: "cursorarrow", color: .orange, speakerKind: .session, isShortLived: true),
        .init(source: "antigravity", name: "Antigravity CLI", symbol: "paperplane", color: .teal, speakerKind: .session, isShortLived: true),
        .init(source: "yobiru", name: "Yobiru", symbol: "antenna.radiowaves.left.and.right", color: .green, speakerKind: .bot, isShortLived: false)
    ]
    static func info(for source: String) -> PlatformInfo {
        all.first { $0.source == source } ?? .init(source: source, name: source, symbol: "app.dashed", color: .secondary, speakerKind: .bot, isShortLived: false)
    }
}

struct PlatformBadge: View {
    let source: String
    var body: some View {
        let platform = PlatformInfo.info(for: source)
        Image(systemName: platform.symbol)
            .font(Theme.Font.icon).foregroundStyle(platform.color)
            .frame(width: Theme.Size.avatar, height: Theme.Size.avatar)
            .accessibilityLabel(platform.name)
            .help(platform.name)
    }
}
