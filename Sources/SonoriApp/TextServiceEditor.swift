import SwiftUI
import SonoriCore

struct TextServiceEditor: View {
    @ObservedObject var model: AppModel
    @Environment(\.dismiss) private var dismiss
    @State private var settings = TextServiceSettings()
    @State private var key = ""
    @State private var message = ""
    var body: some View {
        Form {
            Text("摘要与翻译服务").font(.title2)
            Text("可选的 Chat Completions 兼容服务，与语音供应商独立。只有选择摘要或翻译的回报在播放时发送全文；不会发送其他会话、来源路径或身份。")
            TextField("完整 HTTPS 请求地址", text: $settings.endpoint)
            TextField("模型 ID", text: $settings.model)
            SecureField("API Key（留空保留已保存凭据）", text: $key)
            Text("凭据仅保存到 Sonori 专属钥匙串。更换地址或模型需重新输入凭据；已入队任务仍使用原配置。关闭服务会取消待播任务的文本处理授权，已生成文本仍可播放。").font(.caption)
            if !message.isEmpty { Text(message).foregroundStyle(.red) }
            HStack {
                Button("关闭服务") {
                    model.perform { try model.store.update { state in
                        state.textService = nil
                        for i in state.queue.indices { state.queue[i].textService = nil }
                    } }
                    model.player.cancelTextPreparation()
                    dismiss()
                }
                Spacer()
                Button("取消") { dismiss() }
                Button("保存并允许发送所选回报") { save() }
            }
        }.padding(24).frame(width: 620)
        .onAppear { settings = model.store.snapshot.textService ?? TextServiceSettings() }
    }
    private func save() {
        do {
            _ = try settings.validatedURL()
            let old = model.store.snapshot.textService
            if old?.endpoint != settings.endpoint || old?.model != settings.model { settings.id = UUID() }
            if !key.isEmpty { try TextServiceCredentials.save(key, id: settings.id) }
            guard TextServiceCredentials.read(settings.id) != nil else { throw TextProcessingFailure.missingKey }
            try model.store.update { $0.textService = settings }
            key = ""; dismiss()
        } catch { message = (error as? TextProcessingFailure)?.message ?? "设置未保存。" }
    }
}
