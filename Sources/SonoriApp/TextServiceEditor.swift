import SwiftUI
import SonoriCore
import SonoriAudio

struct TextServiceEditor: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @State private var connecting = false
    @State private var status = ""
    var body: some View {
        ContentStyleEditor(store: store.contentStyle)
        Section {
            HStack {
                Text("摘要服务")
                Spacer()
                Text(status.isEmpty ? Self.restingStatus(store) : status)
                    .font(Theme.Font.body).foregroundStyle(.secondary).lineLimit(1)
                Button("连接…") { connecting = true }.accessibilityLabel("连接摘要服务").accessibilityIdentifier(AXID.summaryConnect)
            }
        } header: { Text("摘要与翻译") } footer: { Text("按需发送正文；摘要附首条需求，最多 2000 字。") }
            .sheet(isPresented: $connecting) {
                TextServiceConnectionSheet(model: model, store: store, status: $status)
            }
    }
    /// 「已连接 · DeepSeek · 上次测试 10月20日 11:02」 while the last test stands, 「DeepSeek · 待测试」 after a configuration change, 「未连接」 without one (#237).
    static func restingStatus(_ store: InboxStore) -> String {
        guard let service = store.snapshot.textService else { return "未连接" }
        let label = (service.provider ?? .custom).label
        return store.connectionVerified(InboxStore.summaryConnectionKey).map { "已连接 · \(label) · " + ConnectionStatus.tested($0) } ?? "\(label) · 待测试"
    }
}

private struct TextServiceConnectionSheet: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @Binding var status: String
    @Environment(\.dismiss) private var dismiss
    @ObservedObject private var credentials = TextServiceCredentials.shared
    @State private var settings = TextServiceSettings()
    @State private var key = ""
    @State private var fallbackKey = ""
    @State private var message = ""
    @State private var testing = false
    @State private var testTask: Task<Void, Never>?
    private enum Field: Hashable { case model, endpoint }
    @FocusState private var editing: Field?
    var body: some View {
        VStack(spacing: Theme.Space.none) {
            Form {
                Section {
                    Picker("服务商", selection: Binding(get: { settings.provider ?? .custom }, set: { provider in
                        settings.provider = provider; settings.endpoint = provider.endpoint
                        settings.model = provider.models.first ?? ""; key = ""
                    })) {
                        ForEach(SummaryProvider.allCases, id: \.self) { Text($0.label).tag($0) }
                    }.accessibilityIdentifier(AXID.summaryProvider)
                    LabeledContent("模型名称") {
                        HStack {
                            TextField("模型名称", text: $settings.model, prompt: Text("模型或接入点 ID"))
                                .labelsHidden().textFieldStyle(.roundedBorder).frame(minWidth: 220)
                                .focused($editing, equals: .model).onSubmit(applyExisting)
                            Menu("推荐模型") {
                                ForEach((settings.provider ?? .custom).models, id: \.self) { name in
                                    Button(name) { settings.model = name; applyExisting() }
                                }
                            }.fixedSize().disabled((settings.provider ?? .custom).models.isEmpty)
                        }
                    }
                    SonoriKeyField(title: "API 密钥", text: $key, hasSavedKey: store.snapshot.textService != nil, onSubmit: connect)
                    if settings.provider == .qwen {
                        Toggle("千问失败时使用 Gemini", isOn: Binding(get: { settings.geminiFallback != false }, set: { settings.geminiFallback = $0 }))
                        SonoriKeyField(title: "Gemini 备用密钥", text: $fallbackKey, prompt: "留空保留已有密钥")
                        Text("仅千问出错后向 Gemini 发送同一正文；取消不切换。手选其他服务时不切换。")
                            .foregroundStyle(.secondary)
                    }
                    SonoriDisclosure("高级") {
                        TextField("HTTPS 服务地址", text: $settings.endpoint).focused($editing, equals: .endpoint).onSubmit(applyExisting)
                        Button("断开并删除密钥", role: .destructive) {
                            guard DestructiveConfirmation.deleteKey(service: (store.snapshot.textService?.provider ?? settings.provider ?? .custom).label).confirm() else { return }
                            guard !testing else { return }
                            testing = true
                            testTask = Task {
                                defer { testing = false; testTask = nil }
                                do {
                                    try await credentials.disable(store: store)
                                    model.player.cancelTextPreparation(); key = ""; status = "未连接"; message = "已断开。"
                                } catch { message = "无法断开服务，请重试。" }
                            }
                        }.disabled(store.snapshot.textService == nil)
                    }
                } header: { Text("摘要服务") } footer: { Text("连接后自动测试；豆包使用已开通的模型或接入点 ID；千问留空密钥时沿用千问语音的密钥。") }
                if credentials.writing {
                    Text(credentials.waitingForSystem ? "仍在等待钥匙串，请处理系统授权；结果尚未确认" : "正在更新密钥…")
                        .foregroundStyle(.secondary)
                }
                if !message.isEmpty { Text(message).font(Theme.Font.body).accessibilityIdentifier(AXID.summaryResult) }
            }.formStyle(.grouped).disabled(testing)
            HStack {
                Button("完成") {
                    if let current = store.snapshot.textService, current != settings, current.provider == settings.provider { connect() }
                    else { dismiss() }
                }.disabled(testing)
                Spacer()
                if testing { ProgressView().controlSize(.regular) }
                Button(testing ? "处理中…" : "连接并测试", action: connect)
                    .keyboardShortcut(.defaultAction)
                    .disabled(testing || (try? settings.validatedURL()) == nil)
            }.padding(Theme.Space.lg)
        }.font(Theme.Font.body).controlSize(.regular).buttonStyle(RegularButtonStyle()).frame(width: Theme.Size.connectionWidth, height: settings.provider == .qwen ? Theme.Size.fallbackConnectionHeight : Theme.Size.connectionHeight)
            .onAppear {
                settings = store.snapshot.textService ?? TextServiceSettings()
                if store.snapshot.textService == nil {
                    settings.provider = .qwen; settings.endpoint = SummaryProvider.qwen.endpoint
                    settings.model = SummaryProvider.qwen.models[0]
                }
            }
            .onChange(of: editing) { previous, _ in
                if previous != nil { applyExisting() }
            }
            .onExitCommand { if !testing { dismiss() } }
            .onDisappear { testTask?.cancel(); key = ""; fallbackKey = "" }
    }
    private func applyExisting() {
        // Commit text fields when editing ends; never send a half-typed destination or model.
        guard let current = store.snapshot.textService, current != settings,
              current.provider == settings.provider, key.isEmpty else { return }
        connect()
    }
    private func connect() {
        guard !testing else { return }
        guard (try? settings.validatedURL()) != nil else { message = "请填写有效的模型和 HTTPS 服务地址。"; return }
        if key.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
           store.snapshot.textService == nil || store.snapshot.textService?.provider != settings.provider {
            // Qwen summary and Qwen TTS use the same DashScope key (as in VibeBuddy).
            // The stored-key read is async (#156): fetch it off the main thread, then
            // resume the flow. testing stays false until the flow truly starts.
            Task {
                guard let shared = settings.provider?.sharedVoiceProvider.flatMap({ VoiceProvider(rawValue: $0) }),
                      let stored = await model.voiceServices.storedKey(shared) else {
                    message = "请输入此服务商的 API 密钥。"
                    return
                }
                key = stored
                connect()
            }
            return
        }
        let consentKey = "summaryTextSendingAllowed:v2:" + (settings.provider?.rawValue ?? "custom") + ":" + settings.endpoint
        // The former explicit “allow sending” action is replaced by a one-time disclosure per destination.
        if !ShellPreferences.runtimeDefaults.bool(forKey: consentKey) {
            let alert = NSAlert()
            alert.messageText = "允许向\((settings.provider ?? .custom).label)发送正文？"
            alert.informativeText = "摘要与翻译按需发送回报正文；摘要另附首条用户需求（最多 2000 字）。连接测试只发送固定示例。千问开启备用时，错误后会向 Gemini 发送同一正文与需求，取消不会切换。服务地址：\(settings.endpoint)"
            alert.addButton(withTitle: "允许发送"); alert.addButton(withTitle: "取消")
            guard alert.runModal() == .alertFirstButtonReturn else { message = "尚未允许发送，原配置保留。"; return }
            ShellPreferences.runtimeDefaults.set(true, forKey: consentKey)
        }
        let configured = settings
        let fallback = settings.provider == .qwen && !fallbackKey.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            ? fallbackKey.trimmingCharacters(in: .whitespacesAndNewlines) : nil
        let enteredKey = key.trimmingCharacters(in: .whitespacesAndNewlines)
        let reading = store.snapshot.milestoneReading ?? ReadingSettings()
        testing = true
        testTask = Task {
            defer { testing = false; testTask = nil }
            do {
                // Stored-key reads run on a worker queue with a timeout (#156): the
                // sheet suspends here instead of freezing on a keychain prompt.
                try await TextServiceCredentials.shared.configure(configured, key: enteredKey,
                    reading: reading, store: store, fallbackKey: fallback)
            } catch {
                message = (error as? TextProcessingFailure)?.message ?? "配置未生效。"; return
            }
            settings = store.snapshot.textService ?? settings
            key = ""; fallbackKey = ""
            guard !ProcessInfo.processInfo.arguments.contains("--ui-smoke-test") else {
                status = "已配置 · 隔离模式"; message = "配置已生效，未测试真实服务。"; return
            }
            status = "测试中…"; message = ""
            do {
                guard let key = try await TextServiceCredentials.shared.read(configured.id) else { throw TextProcessingFailure.missingKey }
                var reading = ReadingSettings(); reading.summary = true
                _ = try await ReportTextService().generate(text: "这是 Sonori 的固定连接测试。示例任务已经完成，等待检查。", reading: reading, service: configured, key: key)
                try Task.checkCancellation()
                status = "已连接 · \((configured.provider ?? .custom).label)"
                message = "连接成功，已收到摘要。"
                try? store.setConnectionVerified(InboxStore.summaryConnectionKey, at: .now)
            } catch {
                if Task.isCancelled { status = "已配置 · 待测试" }
                else { status = "连接出错"; message = (error as? TextProcessingFailure)?.message ?? "测试失败，请重试。"; try? store.setConnectionVerified(InboxStore.summaryConnectionKey, at: nil) }
            }
        }
    }
}
