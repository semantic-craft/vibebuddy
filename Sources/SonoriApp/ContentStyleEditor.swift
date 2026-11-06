import SwiftUI
import SonoriCore

struct ContentStyleEditor: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: ContentStyleStore
    @State private var draft = ContentStyleConfiguration()
    @State private var outcome: SaveOutcome?
    /// What the last 「保存风格」 did (#315): success is a result of its own, not an error.
    enum SaveOutcome: Equatable { case saved, failed(String) }
    var body: some View {
        Section {
            Picker("播报内容", selection: $draft.style) {
                ForEach(ContentStyle.allCases, id: \.self) { Text($0.label).tag($0) }
            }.accessibilityIdentifier("sonori.summary.style")
            Text("\(draft.style.help) \(draft.style.lengthHelp)").foregroundStyle(.secondary).accessibilityIdentifier("sonori.summary.styleHelp")
            Text("作用于所有说话者的摘要；读原文的说话者不改写。人设只管措辞，不随这里变。").foregroundStyle(.secondary)
            if draft.style == .custom {
                TextField("表达偏好", text: $draft.customPrompt, axis: .vertical)
                    .lineLimit(3...6).accessibilityIdentifier("sonori.summary.customStyle")
                Text("\(draft.customPrompt.count) / 2000 字，仅控制表达，不改变事实。")
                    .foregroundStyle(.secondary)
            }
            HStack(spacing: Theme.Space.sm) {
                Button("保存风格") { outcome = Self.save(draft, to: store, model: model) }
                    .disabled(blockedReason != nil).accessibilityIdentifier("sonori.summary.saveStyle")
                switch outcome {
                case .saved?:
                    Label("已保存", systemImage: "checkmark.circle").font(Theme.Font.meta).foregroundStyle(.secondary)
                        .accessibilityIdentifier("sonori.summary.saveResult")
                case .failed(let reason)?:
                    Label(reason, systemImage: "exclamationmark.triangle").font(Theme.Font.meta).foregroundStyle(Theme.Surface.caution)
                        .accessibilityIdentifier("sonori.summary.saveResult")
                case nil:
                    if let reason = blockedReason {
                        Text(reason).font(Theme.Font.meta).foregroundStyle(.secondary).accessibilityIdentifier("sonori.summary.saveHint")
                    }
                }
            }
        } header: { Text("播报内容") }
            .onAppear { draft = store.configuration }
            .onChange(of: draft) { _, _ in outcome = nil }
    }
    private var blockedReason: String? { Self.saveBlockedReason(draft: draft, current: store.configuration) }
    /// Why 「保存风格」 is disabled, in the words shown beside it; nil when it can save.
    static func saveBlockedReason(draft: ContentStyleConfiguration, current: ContentStyleConfiguration) -> String? {
        if draft.customPrompt.count > 2000 { return "超过 2000 字" }
        if draft.style == .custom, draft.customPrompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return "自定义偏好不能为空" }
        if draft == current { return "没有改动" }
        return nil
    }
    /// Saves, tells the shared last-action line, and reports the outcome for the row.
    @discardableResult
    static func save(_ draft: ContentStyleConfiguration, to store: ContentStyleStore, model: AppModel) -> SaveOutcome {
        do { try store.save(draft); model.notice = "播报内容已保存"; return .saved }
        catch { return .failed("风格保存失败，原设置保留。") }
    }
}
