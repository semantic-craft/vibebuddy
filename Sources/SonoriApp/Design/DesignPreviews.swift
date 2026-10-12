import SwiftUI

/// Fixture-only preview: no AppModel, sources, credentials or playback service.
struct DesignPreview: View {
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            SectionHeader(title: "Sonori", subtitle: "设计组件 · 示例数据").accessibilityIdentifier(AXID.previewHeading)
            Button {} label: {
                SonoriRow {
                    Image(systemName: "terminal")
                    Text("Codex · 示例回报").font(Theme.Font.body)
                    Spacer()
                    Text("刚刚").font(Theme.Font.meta).foregroundStyle(.secondary)
                }
            }.buttonStyle(SonoriRowStyle(selected: true))
                .accessibilityLabel("重播示例回报").accessibilityIdentifier(AXID.previewReport)
            TextField("搜索说话者", text: .constant(""))
                .textFieldStyle(SonoriTextFieldStyle()).accessibilityIdentifier(AXID.preview("search"))
            SonoriActionRow(identifier: AXID.preview("speaker"), title: "检查示例说话者", selected: true, value: "正在朗读", activate: {}, actions: [
                SonoriRowAction(id: AXID.preview("speaker.preview"), title: "试听示例说话者", symbol: "play.fill", perform: {})
            ]) {
                Text("示例说话者")
                Spacer()
                Label("正在朗读", systemImage: "waveform")
            }
            AutoReceiveToggle(isOn: .constant(true))
            HStack {
                IconButton(title: "暂停示例朗读", symbol: "pause.fill", identifier: AXID.previewPause) {}
                IconButton(title: "跳过示例回报", symbol: "forward.end.fill", identifier: AXID.previewSkip) {}.disabled(true)
                ProgressView().controlSize(.regular).accessibilityLabel("正在加载示例")
            }
            EmptyState(title: "等待第一条回报", symbol: "tray", detail: "连接平台后，新的回报会出现在这里。", identifier: AXID.previewEmpty) {
                Button("连接平台…") {}.accessibilityIdentifier(AXID.previewConnect)
            }
            Label("无法连接，请重试。", systemImage: "exclamationmark.triangle").foregroundStyle(.secondary)
            Button("重试连接") {}.accessibilityIdentifier(AXID.previewRetry)
        }.font(Theme.Font.body).controlSize(.regular).buttonStyle(RegularButtonStyle())
            .padding(Theme.Space.lg).frame(width: Theme.Size.connectionWidth)
            .background(Theme.Surface.canvas)
    }
}

struct DesignPreviews: PreviewProvider {
    static var previews: some View {
        Group {
            DesignPreview().preferredColorScheme(.light).previewDisplayName("浅色")
            DesignPreview().preferredColorScheme(.dark).previewDisplayName("深色")
            HighContrastDesignPreview().frame(width: Theme.Size.connectionWidth, height: Theme.Size.designPreviewHeight).previewDisplayName("增强对比度")
            DesignPreview().environment(\.dynamicTypeSize, .accessibility3).previewDisplayName("大字号")
        }
    }
}

private struct HighContrastDesignPreview: NSViewRepresentable {
    func makeNSView(context: Context) -> NSHostingView<DesignPreview> {
        let host = NSHostingView(rootView: DesignPreview())
        host.appearance = NSAppearance(named: .accessibilityHighContrastAqua)
        return host
    }
    func updateNSView(_ view: NSHostingView<DesignPreview>, context: Context) {}
}
