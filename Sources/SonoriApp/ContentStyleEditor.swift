import SwiftUI
import SonoriCore

struct ContentStyleEditor: View {
    @ObservedObject var store: ContentStyleStore
    @State private var draft = ContentStyleConfiguration()
    @State private var error = ""
    var body: some View {
        Section {
            Picker("播报内容", selection: $draft.style) {
                ForEach(ContentStyle.allCases, id: \.self) { Text($0.label).tag($0) }
            }.accessibilityIdentifier("sonori.summary.style")
            Text("\(draft.style.help) 中日韩最多 \(draft.style.limits.cjk) 字。").foregroundStyle(.secondary).accessibilityIdentifier("sonori.summary.styleHelp")
            Text("作用于所有说话者的摘要；读原文的说话者不改写。人设只管措辞，不随这里变。").foregroundStyle(.secondary).font(Theme.Font.meta)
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
        } header: { Text("播报内容") }
            .onAppear { draft = store.configuration }
    }
}
