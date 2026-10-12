import SwiftUI
import SonoriCore
import SonoriAudio

struct VoiceProviderSettingsView: View {
    @ObservedObject var services: VoiceServices
    @ObservedObject var store: InboxStore
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text("声音服务商").font(.title2)
                ForEach(VoiceServices.providers, id: \.self) { provider in
                    if provider == .qwen {
                        Text("Grok · 即将支持").foregroundStyle(.secondary)
                    }
                    VoiceProviderRow(provider: provider, services: services, store: store)
                    Divider()
                }
                Text("Key 仅存入 Sonori 自己的钥匙串条目。测试会发送固定示例文本；摘要服务的 Key 独立配置。系统声音可离线播放。").font(.caption).foregroundStyle(.secondary)
            }.padding()
        }.onAppear { services.refresh() }
    }
}

private struct VoiceProviderRow: View {
    let provider: VoiceProvider
    @ObservedObject var services: VoiceServices
    @ObservedObject var store: InboxStore
    @State private var expanded = false
    @State private var key = ""
    @State private var message: String?
    @State private var testing = false
    @State private var testTask: Task<Void, Never>?
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(provider.display).font(.headline)
                Spacer()
                Text(services.statuses[provider] ?? (provider.requiresApiKey ? "未连接" : "免 Key · 待测试")).font(.caption)
                Button(expanded ? "收起" : provider.requiresApiKey ? "连接" : "测试连接") { expanded.toggle() }
            }
            if expanded {
                if provider.requiresApiKey {
                    SecureField("粘贴 API Key（留空保留已保存的 Key）", text: $key)
                    HStack {
                        Button("保存 Key") {
                            do { try services.save(key, provider: provider); key = ""; message = nil }
                            catch { message = "Key 保存失败，请检查钥匙串权限。" }
                        }.disabled(key.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || testing)
                        Button("断开并删除 Key") {
                            do { try services.disconnect(provider); key = ""; message = nil }
                            catch { message = "无法删除 Key，请检查钥匙串权限。" }
                        }.disabled(testing)
                    }
                }
                if provider == .qwen {
                    Picker("区域", selection: Binding(get: { store.snapshot.voiceProviderSettings?[provider.rawValue]?.qwenUseIntl ?? false }, set: { value in
                        do {
                            try store.update {
                                var settings = $0.voiceProviderSettings ?? [:]
                                var item = settings[provider.rawValue] ?? VoiceProviderSettings(); item.qwenUseIntl = value
                                settings[provider.rawValue] = item; $0.voiceProviderSettings = settings
                            }
                            services.routingChanged(provider)
                        } catch { message = "区域设置保存失败" }
                    })) { Text("国内").tag(false); Text("国际").tag(true) }.disabled(testing)
                }
                if provider == .minimax { Text("区域：中国区").font(.caption) }
                Button(testing ? "测试中…" : "测试已保存的配置") {
                    testing = true; message = nil
                    testTask = Task {
                        defer { testing = false; testTask = nil }
                        guard let support = SpeechSynthesis.support(provider) else { return }
                        do {
                            let voice = VoiceProfile(voiceID: support.defaultVoice, language: "zh-CN", provider: provider.rawValue, model: support.defaultModel)
                            _ = try await services.synthesize("这是 Sonori 的声音连接测试。", voice: voice, settings: store.snapshot.voiceProviderSettings?[provider.rawValue] ?? VoiceProviderSettings())
                            if !Task.isCancelled { message = "连接成功，已收到音频。可到阵容试听。" }
                        } catch { if !Task.isCancelled { message = VoiceServices.message(error) } }
                    }
                }.disabled(testing || (provider.requiresApiKey && !services.configured.contains(provider)))
                if !key.isEmpty { Text("请先保存新 Key，再测试。").font(.caption) }
                if let message { Text(message).font(.caption).foregroundStyle(.secondary) }
            }
        }.onDisappear { testTask?.cancel(); key = "" }
    }
}
