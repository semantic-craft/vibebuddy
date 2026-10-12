import SwiftUI

/// S6 appearance fixtures without sources, credentials or playback.
struct LineupDesignPreview: View {
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            SectionHeader(title: "阵容", subtitle: "组件预览 · 示例数据")
                .accessibilityIdentifier(AXID.lineup("preview.heading"))
            TextField("搜索说话者", text: .constant(""))
                .textFieldStyle(SonoriTextFieldStyle())
                .accessibilityIdentifier(AXID.lineup("preview.search"))
            SonoriActionRow(identifier: AXID.lineupRow("preview"), title: "检查示例说话者", selected: true, activate: {}, actions: [
                SonoriRowAction(id: AXID.lineup("preview.play"), title: "试听示例说话者", symbol: "play.fill", perform: {})
            ]) {
                Image(systemName: "terminal").font(Theme.Font.icon)
                    .frame(width: Theme.Size.avatar, height: Theme.Size.avatar)
                Text("示例说话者").font(Theme.Font.body)
                Text("跟随默认").foregroundStyle(.secondary)
                Spacer()
                Text("刚刚").font(Theme.Font.meta).foregroundStyle(.secondary)
            }
            EmptyState(title: "没有已结束的会话", symbol: "tray", detail: "活跃会话仍显示在阵容中。", identifier: AXID.lineup("preview.empty")) {
                Button("显示活跃会话") {}.accessibilityIdentifier(AXID.lineup("preview.active"))
            }
        }.font(Theme.Font.body).controlSize(.regular).buttonStyle(RegularButtonStyle())
            .padding(Theme.Space.lg).frame(width: Theme.Size.presetWidth)
            .background(Theme.Surface.canvas)
    }
}

struct LineupDesignPreviews: PreviewProvider {
    static var previews: some View {
        Group {
            LineupDesignPreview().preferredColorScheme(.light).previewDisplayName("S6 浅色")
            LineupDesignPreview().preferredColorScheme(.dark).previewDisplayName("S6 深色")
            LineupContrastPreview().previewDisplayName("S6 增强对比度")
            LineupDesignPreview().environment(\.dynamicTypeSize, .accessibility3).previewDisplayName("S6 大字号")
        }
    }
}

private struct LineupContrastPreview: NSViewRepresentable {
    func makeNSView(context: Context) -> NSHostingView<LineupDesignPreview> {
        let view = NSHostingView(rootView: LineupDesignPreview())
        view.appearance = NSAppearance(named: .accessibilityHighContrastAqua)
        return view
    }
    func updateNSView(_ view: NSHostingView<LineupDesignPreview>, context: Context) {}
}
