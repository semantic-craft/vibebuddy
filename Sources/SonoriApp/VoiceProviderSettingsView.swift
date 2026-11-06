import SwiftUI
import SonoriCore
import SonoriAudio

struct VoiceProviderSettingsView: View {
    @ObservedObject var services: VoiceServices
    @ObservedObject var store: InboxStore
    var body: some View {
        Section {
            LabeledContent("系统声音", value: "离线可用")
            ForEach(VoiceServices.providers, id: \.self) { provider in
                VoiceProviderRow(provider: provider, services: services, store: store)
            }
        } header: { Text("声音") } footer: { Text("密钥安全保存在本机。连接测试只发送固定示例。") }
            .onAppear { services.refresh() }
    }
}

/// One provider: its status, the one button that status calls for (#314), and ⋯ once a key is saved.
private struct VoiceProviderRow: View {
    let provider: VoiceProvider
    @ObservedObject var services: VoiceServices
    @ObservedObject var store: InboxStore
    @State private var connecting = false
    @State private var task: Task<Void, Never>?
    private var name: String { LineupCatalog.providerName(provider.rawValue) }
    private var status: ConnectionStatus { services.status(provider) }
    var body: some View {
        HStack(spacing: Theme.Space.sm) {
            BrandTile(mark: .provider(provider.rawValue), size: Theme.Size.tileInline)
            Text(name)
            Spacer()
            Text(status.text)
                .font(Theme.Font.body).foregroundStyle(.secondary).lineLimit(1)
                .accessibilityLabel(name + "连接状态").accessibilityValue(status.text)
                .accessibilityIdentifier(AXID.voiceStatus(provider.rawValue))
            if let action = status.action {
                Button(action.title) { perform(action) }
                    .accessibilityIdentifier(AXID.voiceConnect(provider.rawValue)).accessibilityLabel(action.label(name))
            } else {
                ProgressView().controlSize(.regular).accessibilityLabel(name + status.text)
            }
            if provider.requiresApiKey && services.configured.contains(provider) && !services.isEnvironmentManaged(provider) {
                Menu {
                    Button("更换密钥…") { connecting = true }.accessibilityIdentifier(AXID.child(AXID.voiceMore(provider.rawValue), "replace"))
                    Button("断开并删除密钥", role: .destructive) { disconnect() }.accessibilityIdentifier(AXID.child(AXID.voiceMore(provider.rawValue), "disconnect"))
                } label: { Label(name + "更多操作", systemImage: "ellipsis.circle").labelStyle(.iconOnly).font(Theme.Font.icon).hitArea() }
                    .fixedSize()
                    .disabled(status.action == nil)
                    .accessibilityLabel(name + "更多操作").accessibilityIdentifier(AXID.voiceMore(provider.rawValue))
            }
        }
        .sheet(isPresented: $connecting) { VoiceConnectionSheet(provider: provider, services: services, store: store) }
        .onDisappear { task?.cancel() }
    }
    private func perform(_ action: ConnectionAction) {
        switch action {
        case .connect: connecting = true
        case .retryRead: services.refresh()
        case .test, .retest:
            task?.cancel()
            task = Task { await services.test(provider, settings: store.snapshot.voiceProviderSettings?[provider.rawValue] ?? VoiceProviderSettings()) }
        }
    }
    private func disconnect() {
        guard DestructiveConfirmation.deleteKey(service: name).confirm() else { return }
        task?.cancel()
        task = Task { try? await services.disconnect(provider) }
    }
}

extension VoiceProvider: Identifiable {
    public var id: String { rawValue }
}

struct VoiceConnectionSheet: View {
    let provider: VoiceProvider
    @ObservedObject var services: VoiceServices
    @ObservedObject var store: InboxStore
    @Environment(\.dismiss) private var dismiss
    @State private var key = ""
    @State private var message = ""
    @State private var testing = false
    @State private var testTask: Task<Void, Never>?
    var body: some View {
        VStack(spacing: Theme.Space.none) {
            Form {
                Section {
                    #if DEBUG || SONORI_DEVELOPMENT
                    if services.isEnvironmentManaged(provider) {
                        Text(services.configured.contains(provider)
                            ? "开发版：由 1Password 提供密钥，更新后请重新启动。"
                            : "开发版：未取得 1Password 凭据。请解锁 1Password 后重新打开 Sonori。")
                    } else if provider.requiresApiKey {
                        SonoriKeyField(title: "API 密钥", text: $key, hasSavedKey: services.configured.contains(provider), onSubmit: connect)
                    }
                    #else
                    if provider.requiresApiKey {
                        SonoriKeyField(title: "API 密钥", text: $key, hasSavedKey: services.configured.contains(provider), onSubmit: connect)
                    }
                    #endif
                    LabeledContent("状态", value: services.status(provider).text)
                    SonoriDisclosure("高级") {
                        if provider == .qwen {
                            Picker("服务区域", selection: Binding(get: { store.snapshot.voiceProviderSettings?[provider.rawValue]?.qwenUseIntl ?? false }, set: { value in
                                do {
                                    try store.updateVoiceProviderSettings(provider.rawValue) { $0.qwenUseIntl = value }
                                    services.routingChanged(provider)
                                    if services.configured.contains(provider) { connect() }
                                } catch { message = "区域设置未生效。" }
                            })) { Text("国内").tag(false); Text("国际").tag(true) }
                        }
                        if provider == .minimax { LabeledContent("服务区域", value: "中国区") }
                        if provider.requiresApiKey && !services.isEnvironmentManaged(provider) {
                            Button("断开并删除密钥", role: .destructive) {
                                guard DestructiveConfirmation.deleteKey(service: LineupCatalog.providerName(provider.rawValue)).confirm() else { return }
                                guard !testing else { return }
                                testing = true
                                testTask = Task {
                                    defer { testing = false; testTask = nil }
                                    do { try await services.disconnect(provider); key = ""; message = "已断开。" }
                                    catch { message = "无法删除密钥，请检查钥匙串权限。" }
                                }
                            }.disabled(!services.configured.contains(provider))
                        }
                    }
                } header: { Text(LineupCatalog.providerName(provider.rawValue)) } footer: {
                    Text(provider == .edgeTTS ? "文本发往微软非官方接口；首次发送需确认。" : "连接后自动测试；配置立即生效。")
                }
                if !message.isEmpty { Text(message).font(Theme.Font.body).accessibilityIdentifier(AXID.voiceConnectionResult) }
            }.formStyle(.grouped).disabled(testing || services.mutating.contains(provider))
            HStack {
                Button("完成") { dismiss() }.keyboardShortcut(.cancelAction).disabled(testing)
                Spacer()
                if testing { ProgressView().controlSize(.regular) }
                Button(primaryTitle, action: connect)
                    .keyboardShortcut(.defaultAction)
                    .disabled(testing || (provider.requiresApiKey && key.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !services.configured.contains(provider)))
            }.padding(Theme.Space.lg)
        }.font(Theme.Font.body).controlSize(.regular).buttonStyle(RegularButtonStyle()).frame(width: Theme.Size.voiceWidth, height: Theme.Size.voiceHeight)
            .onDisappear { testTask?.cancel(); key = "" }
    }
    /// 「连接并测试」 with a new key; the row's own word otherwise, so the sheet and the row agree (#314).
    private var primaryTitle: String {
        if testing { return "处理中…" }
        let entered = !key.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        switch services.status(provider).action {
        case .test? where !entered: return "测试"
        case .retest? where !entered: return "重新测试"
        default: return "连接并测试"
        }
    }
    private func connect() {
        guard !testing else { return }
        guard !services.mutating.contains(provider) else { return }
        let enteredKey = key
        testing = true; message = ""
        testTask = Task {
            defer { testing = false; testTask = nil }
            do {
                if !enteredKey.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    try await services.save(enteredKey, provider: provider); key = ""
                }
            } catch { message = "密钥未生效，请检查钥匙串权限。"; return }
            guard !Task.isCancelled else { return }
            switch await services.test(provider, settings: store.snapshot.voiceProviderSettings?[provider.rawValue] ?? VoiceProviderSettings()) {
            case .success: message = services.status(provider) == .isolated ? "隔离模式：配置已生效，未测试真实服务。" : "连接成功，已收到音频。"
            case .failure(let error): if !Task.isCancelled { message = VoiceServices.message(error) }
            }
        }
    }
}
