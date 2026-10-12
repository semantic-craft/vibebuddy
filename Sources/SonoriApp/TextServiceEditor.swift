import SwiftUI
import SonoriCore

struct TextServiceEditor: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @State private var settings = TextServiceSettings()
    @State private var reading = ReadingSettings()
    @State private var key = ""
    @State private var message = ""
    var body: some View {
        Form {
            Picker("服务商", selection: Binding(get: { settings.provider ?? .custom }, set: { provider in
                settings.provider = provider; settings.endpoint = provider.endpoint
                settings.model = provider.models.first ?? ""; key = ""
            })) {
                ForEach(SummaryProvider.allCases, id: \.self) { Text($0.label).tag($0) }
            }.accessibilityIdentifier("summary-provider")
            HStack {
                TextField("模型 ID", text: $settings.model)
                Menu("推荐模型") {
                    ForEach((settings.provider ?? .custom).models, id: \.self) { name in
                        Button(name) { settings.model = name }
                    }
                }.disabled((settings.provider ?? .custom).models.isEmpty)
            }
            if settings.provider == .doubao { Text("填写火山方舟已开通的模型 ID 或推理接入点 ID。").font(.caption) }
            DisclosureGroup("服务地址") { TextField("HTTPS 请求地址", text: $settings.endpoint) }
            SecureField("API Key（留空保留现有凭据）", text: $key)
            Picker("默认里程碑朗读", selection: $reading.summary) {
                Text("读原文").tag(false); Text("读摘要").tag(true)
            }
            Picker("默认朗读语言", selection: $reading.language) {
                ForEach(ReadingLanguage.allCases, id: \.self) { Text($0.label).tag($0) }
            }
            Text("仅在需要摘要或翻译时发送回报正文；摘要另附本会话第一条用户消息（最多 2000 字）。来源没有该消息时省略，不补猜。Yobiru 回执没有会话需求。").font(.caption).foregroundStyle(.secondary)
            Text("摘要失败时保留原文并注明；需要翻译却失败时停止播报，避免用目标语言音色读错原文。bot 的独立朗读偏好优先于本页默认值；“每次全文朗读”优先于摘要。已入队任务保留原配置。").font(.caption).foregroundStyle(.secondary)
            if !message.isEmpty { Text(message).font(.caption).accessibilityIdentifier("summary-result") }
            HStack {
                Button("关闭服务") {
                    do {
                        try store.update { state in
                            state.textService = nil
                            for i in state.queue.indices { state.queue[i].textService = nil }
                        }
                        model.player.cancelTextPreparation(); message = "服务已关闭，原文保留。"
                    } catch { message = "关闭服务未保存。" }
                }
                Spacer()
                Button("保存朗读偏好") {
                    do { try store.update { $0.milestoneReading = reading }; message = "朗读偏好已保存。" }
                    catch { message = "朗读偏好未保存。" }
                }
                Button("保存服务并允许发送") { save() }
            }
        }.padding(24)
        .onAppear {
            settings = store.snapshot.textService ?? TextServiceSettings()
            if store.snapshot.textService == nil { settings.provider = .deepseek; settings.endpoint = SummaryProvider.deepseek.endpoint; settings.model = SummaryProvider.deepseek.models[0] }
            reading = store.snapshot.milestoneReading ?? ReadingSettings()
        }
    }
    private func save() {
        do {
            _ = try settings.validatedURL()
            let old = store.snapshot.textService
            if old?.endpoint != settings.endpoint || old?.model != settings.model { settings.id = UUID() }
            if !key.isEmpty { try TextServiceCredentials.save(key, id: settings.id) }
            guard TextServiceCredentials.read(settings.id) != nil else { throw TextProcessingFailure.missingKey }
            try store.update { $0.textService = settings; $0.milestoneReading = reading }
            key = ""; message = "服务和朗读偏好已保存。"
        } catch { message = (error as? TextProcessingFailure)?.message ?? "设置未保存。" }
    }
}
