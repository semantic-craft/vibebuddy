import SwiftUI

struct AutoReceivePreview: View {
    @State private var enabled = true
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.lg) {
            Text("Codex · 平台").font(Theme.Font.headline)
            AutoReceiveToggle(isOn: $enabled)
            AutoReceiveToggle(isOn: .constant(false))
            AutoReceiveToggle(isOn: .constant(true)).disabled(true)
            Text("新会话跟随平台默认声音；未单独设置或钉住的会话，7 天无新回报后隐藏，30 天移出阵容。历史保留。").font(Theme.Font.body).foregroundStyle(.secondary)
        }.padding(Theme.Space.lg).frame(width: Theme.Size.connectionWidth).background(Theme.Surface.canvas)
    }
}

struct AutoReceivePreviews: PreviewProvider {
    static var previews: some View {
        Group {
            AutoReceivePreview().preferredColorScheme(.light).previewDisplayName("S7 浅色")
            AutoReceivePreview().preferredColorScheme(.dark).previewDisplayName("S7 深色")
            AutoReceiveContrastPreview().previewDisplayName("S7 增强对比度")
            AutoReceivePreview().environment(\.dynamicTypeSize, .accessibility3).previewDisplayName("S7 大字号")
        }
    }
}
private struct AutoReceiveContrastPreview: NSViewRepresentable {
    func makeNSView(context: Context) -> NSHostingView<AutoReceivePreview> {
        let host = NSHostingView(rootView: AutoReceivePreview())
        host.appearance = NSAppearance(named: .accessibilityHighContrastAqua)
        return host
    }
    func updateNSView(_ view: NSHostingView<AutoReceivePreview>, context: Context) {}
}
