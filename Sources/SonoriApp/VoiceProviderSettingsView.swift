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

private struct VoiceProviderRow: View {
    let provider: VoiceProvider
    @ObservedObject var services: VoiceServices
    @ObservedObject var store: InboxStore
    @State private var connecting = false
    var body: some View {
        HStack(spacing: Theme.Space.sm) {
            BrandTile(mark: .provider(provider.rawValue), size: Theme.Size.tileInline)
            Text(LineupCatalog.providerName(provider.rawValue))
            Spacer()
            Text(services.statuses[provider] ?? (provider.requiresApiKey ? "未连接" : "无需密钥 · 待测试"))
                .font(Theme.Font.body).foregroundStyle(.secondary).lineLimit(1)
                .accessibilityLabel(LineupCatalog.providerName(provider.rawValue) + "连接状态")
                .accessibilityValue(services.statuses[provider] ?? "待连接")
            Button("连接…") { connecting = true }.accessibilityIdentifier(AXID.voiceConnect(provider.rawValue)).accessibilityLabel("连接 \(LineupCatalog.providerName(provider.rawValue))")
        }.sheet(isPresented: $connecting) {
            VoiceConnectionSheet(provider: provider, services: services, store: store)
        }
    }
}

private struct VoiceConnectionSheet: View {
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
                    LabeledContent("状态", value: services.statuses[provider] ?? "待连接")
                    SonoriDisclosure("高级") {
                        if provider == .qwen {
                            Picker("服务区域", selection: Binding(get: { store.snapshot.voiceProviderSettings?[provider.rawValue]?.qwenUseIntl ?? false }, set: { value in
                                do {
                                    try store.update {
                                        var settings = $0.voiceProviderSettings ?? [:]
                                        var item = settings[provider.rawValue] ?? VoiceProviderSettings(); item.qwenUseIntl = value
                                        settings[provider.rawValue] = item; $0.voiceProviderSettings = settings
                                    }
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
                Button(testing ? "处理中…" : "连接并测试", action: connect)
                    .keyboardShortcut(.defaultAction)
                    .disabled(testing || (provider.requiresApiKey && key.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !services.configured.contains(provider)))
            }.padding(Theme.Space.lg)
        }.font(Theme.Font.body).controlSize(.regular).buttonStyle(RegularButtonStyle()).frame(width: Theme.Size.voiceWidth, height: Theme.Size.voiceHeight)
            .onDisappear { testTask?.cancel(); key = "" }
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
            guard !ProcessInfo.processInfo.arguments.contains("--ui-smoke-test") else {
                message = "隔离模式：配置已生效，未测试真实服务。"; return
            }
            guard let support = SpeechSynthesis.support(provider) else { return }
            do {
                let voice = VoiceProfile(voiceID: support.defaultVoice, language: "zh-CN", provider: provider.rawValue, model: support.defaultModel)
                _ = try await services.synthesize("这是 Sonori 的声音连接测试。", voice: voice, settings: store.snapshot.voiceProviderSettings?[provider.rawValue] ?? VoiceProviderSettings())
                if !Task.isCancelled { message = "连接成功，已收到音频。" }
            } catch { if !Task.isCancelled { message = VoiceServices.message(error) } }
        }
    }
}
