import SwiftUI
import SonoriCore
import SonoriAudio

/// One source for the summary row (#314): the status it shows and reads out, and the one button for it.
enum SummaryConnectionStatus: Equatable {
    case unconfigured
    case untested(label: String)
    /// nil: tested this session; a date: the test kept from an earlier launch (#237).
    case verified(label: String, at: Date?)
    case testing(label: String)
    /// An isolated run only confirms the configuration; no service is reached.
    case isolated(label: String)
    case failed(label: String, reason: String)
    /// What the store says: 「已连接 · DeepSeek · 上次测试 10月20日 11:02」 while the last test stands,
    /// 「DeepSeek · 待测试」 after a configuration change, 「未连接」 without one.
    @MainActor static func resolve(_ store: InboxStore) -> SummaryConnectionStatus {
        guard let service = store.snapshot.textService else { return .unconfigured }
        let label = (service.provider ?? .custom).label
        return store.connectionVerified(InboxStore.summaryConnectionKey).map { .verified(label: label, at: $0) } ?? .untested(label: label)
    }
    var text: String {
        switch self {
        case .unconfigured: "未连接"
        case .untested(let label): "\(label) · 待测试"
        case .verified(let label, .none): "已连接 · \(label)"
        case .verified(let label, .some(let date)): "已连接 · \(label) · " + ConnectionStatus.tested(date)
        case .testing(let label): "\(label) · 正在测试…"
        case .isolated(let label): "\(label) · 已配置 · 隔离模式"
        case .failed(let label, let reason): "\(label) · 出错 · \(reason)"
        }
    }
    var action: ConnectionAction? {
        switch self {
        case .unconfigured: .connect
        case .untested, .isolated: .test
        case .verified, .failed: .retest
        case .testing: nil
        }
    }
}

struct TextServiceEditor: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @State private var connecting = false
    /// What the sheet or a row test last reported; nil falls back to the store.
    @State private var status: SummaryConnectionStatus?
    @State private var testTask: Task<Void, Never>?
    static let testText = "这是 Sonori 的固定连接测试。示例任务已经完成，等待检查。"
    private var current: SummaryConnectionStatus { status ?? SummaryConnectionStatus.resolve(store) }
    var body: some View {
        ContentStyleEditor(model: model, store: store.contentStyle)
        Section {
            HStack(spacing: Theme.Space.sm) {
                Text("摘要服务")
                Spacer()
                Text(current.text)
                    .font(Theme.Font.body).foregroundStyle(.secondary).lineLimit(1)
                    .accessibilityLabel("摘要服务连接状态").accessibilityValue(current.text).accessibilityIdentifier(AXID.summaryStatus)
                if let action = current.action {
                    Button(action.title) { perform(action) }.accessibilityLabel(action.label("摘要服务")).accessibilityIdentifier(AXID.summaryConnect)
                } else {
                    ProgressView().controlSize(.regular).accessibilityLabel("摘要服务" + current.text)
                }
                if store.snapshot.textService != nil {
                    Menu {
                        Button("更换服务或密钥…") { connecting = true }.accessibilityIdentifier(AXID.child(AXID.summaryMore, "replace"))
                        Button("断开并删除密钥", role: .destructive) { disconnect() }.accessibilityIdentifier(AXID.child(AXID.summaryMore, "disconnect"))
                    } label: { Label("摘要服务更多操作", systemImage: "ellipsis.circle").labelStyle(.iconOnly).font(Theme.Font.icon).hitArea() }
                        .fixedSize()
                        .disabled(current.action == nil)
                        .accessibilityLabel("摘要服务更多操作").accessibilityIdentifier(AXID.summaryMore)
                }
            }
        } header: { Text("摘要与翻译") } footer: { Text("按需发送正文；摘要附首条需求，最多 2000 字。") }
            .sheet(isPresented: $connecting) {
                TextServiceConnectionSheet(model: model, store: store, status: $status)
            }
            .onDisappear { testTask?.cancel() }
    }
    private func perform(_ action: ConnectionAction) {
        switch action {
        case .connect, .retryRead: connecting = true
        case .test, .retest:
            guard let configured = store.snapshot.textService else { connecting = true; return }
            guard Self.sendingAllowed(configured) else { return }
            testTask?.cancel()
            testTask = Task {
                status = .testing(label: (configured.provider ?? .custom).label)
                status = await Self.runTest(configured, store: store)
            }
        }
    }
    private func disconnect() {
        let label = (store.snapshot.textService?.provider ?? .custom).label
        guard DestructiveConfirmation.deleteKey(service: label).confirm() else { return }
        testTask?.cancel()
        testTask = Task {
            do {
                try await TextServiceCredentials.shared.disable(store: store)
                model.player.cancelTextPreparation(); status = .unconfigured
            } catch { status = .failed(label: label, reason: "无法断开服务，请重试。") }
        }
    }
    /// One-time disclosure per destination, replacing the former explicit “allow sending” action;
    /// the row test and the sheet both go through it.
    static func sendingAllowed(_ settings: TextServiceSettings) -> Bool {
        let consentKey = "summaryTextSendingAllowed:v2:" + (settings.provider?.rawValue ?? "custom") + ":" + settings.endpoint
        if ShellPreferences.runtimeDefaults.bool(forKey: consentKey) { return true }
        let alert = NSAlert()
        alert.messageText = "允许向\((settings.provider ?? .custom).label)发送正文？"
        alert.informativeText = "摘要与翻译按需发送回报正文；摘要另附首条用户需求（最多 2000 字）。连接测试只发送固定示例。千问开启备用时，错误后会向 Gemini 发送同一正文与需求，取消不会切换。服务地址：\(settings.endpoint)"
        alert.addButton(withTitle: "允许发送"); alert.addButton(withTitle: "取消")
        guard alert.runModal() == .alertFirstButtonReturn else { return false }
        ShellPreferences.runtimeDefaults.set(true, forKey: consentKey)
        return true
    }
    /// The fixed-sample test the row and the sheet share; what it returns is what the row shows.
    /// Stored-key reads run on a worker queue with a timeout (#156): callers suspend instead of
    /// freezing on a keychain prompt.
    static func runTest(_ configured: TextServiceSettings, store: InboxStore, isolated: Bool = VerificationRuntime.isolated) async -> SummaryConnectionStatus {
        let label = (configured.provider ?? .custom).label
        if isolated { return .isolated(label: label) }
        do {
            guard let key = try await TextServiceCredentials.shared.read(configured.id) else { throw TextProcessingFailure.missingKey }
            var reading = ReadingSettings(); reading.summary = true
            _ = try await ReportTextService().generate(text: testText, reading: reading, service: configured, key: key)
            try Task.checkCancellation()
            try? store.setConnectionVerified(InboxStore.summaryConnectionKey, at: .now)
            return .verified(label: label, at: nil)
        } catch {
            if Task.isCancelled { return SummaryConnectionStatus.resolve(store) }
            try? store.setConnectionVerified(InboxStore.summaryConnectionKey, at: nil)
            return .failed(label: label, reason: (error as? TextProcessingFailure)?.message ?? "测试失败，请重试。")
        }
    }
}

private struct TextServiceConnectionSheet: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @Binding var status: SummaryConnectionStatus?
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
                                .labelsHidden().textFieldStyle(.roundedBorder).frame(minWidth: Theme.Size.toolbarSearchWidth)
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
                                    model.player.cancelTextPreparation(); key = ""; status = .unconfigured; message = "已断开。"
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
        guard TextServiceEditor.sendingAllowed(settings) else { message = "尚未允许发送，原配置保留。"; return }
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
            let tested = store.snapshot.textService ?? configured
            status = .testing(label: (tested.provider ?? .custom).label); message = ""
            let result = await TextServiceEditor.runTest(tested, store: store)
            status = result
            switch result {
            case .isolated: message = "配置已生效，未测试真实服务。"
            case .verified: message = "连接成功，已收到摘要。"
            case .failed(_, let reason): message = reason
            case .unconfigured, .untested, .testing: break
            }
        }
    }
}
