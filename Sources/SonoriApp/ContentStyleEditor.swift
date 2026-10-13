import SwiftUI
import SonoriCore

struct ContentStyleEditor: View {
    @ObservedObject var store: ContentStyleStore
    @State private var draft = ContentStyleConfiguration()
    @State private var error = ""
    var body: some View {
        Section {
            Picker("汇报风格", selection: $draft.style) {
                ForEach(ContentStyle.allCases, id: \.self) { Text($0.label).tag($0) }
            }.accessibilityIdentifier("sonori.summary.style")
            if draft.style == .custom {
                TextField("表达偏好", text: $draft.customPrompt, axis: .vertical)
                    .lineLimit(3...6).accessibilityIdentifier("sonori.summary.customStyle")
                Text("\(draft.customPrompt.count) / 2000 字，仅控制表达，不改变事实。")
                    .foregroundStyle(.secondary)
            }
            if !error.isEmpty { Text(error).foregroundStyle(.secondary) }
            Button("保存风格") {
                do { try store.save(draft); error = "已保存" }
                catch { self.error = "风格保存失败，原设置保留。" }
            }.disabled(!draft.isValid || draft == store.configuration)
        } header: { Text("汇报表达") }
            .onAppear { draft = store.configuration }
    }
}
