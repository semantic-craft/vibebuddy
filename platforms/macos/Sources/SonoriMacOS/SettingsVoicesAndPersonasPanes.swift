import OSLog
import SwiftUI

struct VoicesSettingsPane: View {
    private static let logger = Logger(subsystem: "com.vibebuddy.mac", category: "VoicesSettings")

    let bridge: SonoriBridge
    let voices: VoicesSettingsSnapshot
    let bulletinSettings: BulletinSettingsSnapshot
    @State private var editingKeyProvider: VoiceProviderId?
    @State private var apiKeyDraft: String = ""
    @State private var credentialError: String?
    @Environment(\.colorScheme) private var colorScheme

    private var retryableProviders: [ProviderRowSnapshot] {
        voices.providers.filter { $0.primaryAction == .retryRead }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            Text("语音服务商与摘要").font(.system(size: 16, weight: .semibold))
            HStack(spacing: 16) {
                Picker(
                    "摘要引擎",
                    selection: Binding(
                        get: { voices.summaryProvider },
                        set: { bridge.send(.selectSummaryProvider($0)) }
                    )
                ) {
                    ForEach(SummaryProvider.allCases, id: \.self) { p in
                        Text(p.title).tag(p)
                    }
                }
                Picker(
                    "默认形态",
                    selection: Binding(
                        get: { voices.summaryForm },
                        set: { bridge.send(.selectSummaryForm($0)) }
                    )
                ) {
                    ForEach(SummaryForm.allCases, id: \.self) { f in
                        Text(f.title).tag(f)
                    }
                }
            }
            GeminiDecisionTriageBar(bridge: bridge, settings: bulletinSettings)
            if retryableProviders.count > 1, let firstRetryable = retryableProviders.first {
                keychainMigrationCard(triggerProvider: firstRetryable.provider)
            }
            ForEach(voices.providers, id: \.provider) { card in
                providerCardView(card)
            }
        }
    }

    private func keychainMigrationCard(triggerProvider: VoiceProviderId) -> some View {
        HStack(alignment: .center, spacing: 12) {
            Image(systemName: "key.fill")
                .font(.system(size: 18, weight: .semibold))
                .foregroundStyle(CalmNativeTheme.Surface.caution(colorScheme))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text("钥匙串密钥待迁入或重新授权")
                    .font(.system(size: 13, weight: .semibold))
                Text("批准一次系统钥匙串弹窗即可恢复密钥包中的云端服务商（最多等待 60 秒完成密码或触控 ID 验证）。")
                    .font(.system(size: 12))
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Button("一键迁入 / 重新读取全部密钥") {
                bridge.send(.triggerVoiceProviderAction(provider: triggerProvider, action: .retryRead))
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.small)
            .accessibilityIdentifier("vibebuddy.settings.voices.migrateAll")
        }
        .padding(12)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                .fill(CalmNativeTheme.Surface.card(colorScheme))
        )
        .overlay(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                .strokeBorder(CalmNativeTheme.Surface.caution(colorScheme).opacity(0.35), lineWidth: 1)
        )
    }

    private func providerCardView(_ card: ProviderRowSnapshot) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                BrandTileView(spec: card.brandTile, size: 28)
                VStack(alignment: .leading, spacing: 2) {
                    Text(card.brandTile.label).font(.system(size: 13, weight: .semibold))
                    Text("\(card.statusText) · 默认音色 \(card.defaultVoiceId)")
                        .font(.system(size: 11))
                        .foregroundStyle(.secondary)
                    if let error = card.lastError, !error.isEmpty {
                        Text(error)
                            .font(.system(size: 11))
                            .foregroundStyle(.red)
                            .accessibilityIdentifier("sonori.settings.voices.error.\(card.slug)")
                    }
                }
                Spacer()
                if card.primaryAction == .retryRead {
                    Button("重新读取") {
                        bridge.send(.triggerVoiceProviderAction(provider: card.provider, action: .retryRead))
                    }
                    .controlSize(.small)
                    .accessibilityIdentifier("sonori.settings.voices.retry.\(card.slug)")
                }
                Button("试听") {
                    bridge.send(.triggerVoiceProviderAction(provider: card.provider, action: .test))
                }
                .controlSize(.small)
                if card.requiresApiKey {
                    Button(editingKeyProvider == card.provider ? "收起密钥" : "配置密钥") {
                        editingKeyProvider = editingKeyProvider == card.provider ? nil : card.provider
                        apiKeyDraft = ""
                        credentialError = nil
                    }
                    .controlSize(.small)
                    .accessibilityIdentifier("sonori.settings.voices.key.\(card.slug)")
                }
            }
            if editingKeyProvider == card.provider {
                keyEditorRow(for: card)
            }
            if card.provider == .deepseek {
                Text("同一密钥用于语音、摘要与简报。音色可选海星（女声）或暗潮（男声），自动识别语种；语速与音高暂不支持。")
                    .font(.system(size: 13))
                    .foregroundStyle(.secondary)
            }
        }
        .padding(10)
        .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg).fill(CalmNativeTheme.Surface.card(colorScheme)))
    }

    private func keyEditorRow(for card: ProviderRowSnapshot) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                SecureField("输入 \(card.brandTile.label) API Key", text: $apiKeyDraft)
                    .textFieldStyle(.roundedBorder)
                    .controlSize(.small)
                Button("保存") {
                    performCredentialAction(.saveVoiceKey(provider: card.provider, secret: apiKeyDraft)) {
                        editingKeyProvider = nil
                        apiKeyDraft = ""
                    }
                }
                .controlSize(.small)
                Button("删除") {
                    performCredentialAction(.deleteVoiceKey(provider: card.provider)) {
                        editingKeyProvider = nil
                        apiKeyDraft = ""
                    }
                }
                .controlSize(.small)
            }
            if let credentialError {
                Text(credentialError)
                    .font(.system(size: 11))
                    .foregroundStyle(.red)
                    .accessibilityIdentifier("sonori.settings.voices.keyError.\(card.slug)")
            }
        }
    }

    private func performCredentialAction(_ action: HostCredentialAction, onSuccess: () -> Void) {
        do {
            try bridge.dispatchCredentialAction(action)
            credentialError = nil
            onSuccess()
        } catch {
            let message = (error as? LocalizedError)?.errorDescription ?? String(describing: error)
            Self.logger.error("Credential action failed: \(message, privacy: .public)")
            credentialError = message
        }
    }
}

struct PersonasSettingsPane: View {
    let bridge: SonoriBridge
    let personas: PersonasSettingsSnapshot
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            VStack(alignment: .leading, spacing: 4) {
                Text("播报风格").font(.system(size: 16, weight: .semibold))
                Text("纪实文体决定客观体裁，角色口吻赋予鲜明人设；同一风格同时驱动语音口播与屏幕便签。")
                    .font(.system(size: 13))
                    .foregroundStyle(.secondary)
            }
            ForEach(personas.styleGroups) { group in
                VStack(alignment: .leading, spacing: CalmNativeTheme.Space.xs) {
                    Text(group.title).font(.system(size: 15, weight: .semibold))
                    Text(group.subtitle).font(.system(size: 13)).foregroundStyle(.secondary)
                    ForEach(group.items) { card in
                        HStack(spacing: 12) {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(card.title).font(.system(size: 13, weight: .semibold))
                                Text(card.subtitle).font(.system(size: 13)).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Button("试听") { bridge.send(.previewPersona(card.id)) }
                                .controlSize(.regular)
                                .accessibilityLabel("试听\(card.title)")
                                .accessibilityIdentifier("sonori.settings.persona.preview.\(card.id)")
                            Button(card.isSelected ? "已启用" : "设为全局") {
                                bridge.send(.setGlobalPersona(card.id == "standard" ? nil : card.id))
                            }
                            .controlSize(.regular)
                            .accessibilityValue(card.isSelected ? "已启用" : "未启用")
                            .accessibilityIdentifier("sonori.settings.persona.\(card.id)")
                        }
                        .padding(10)
                        .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg).fill(CalmNativeTheme.Surface.card(colorScheme)))
                    }
                }
            }
            VStack(alignment: .leading, spacing: 6) {
                Text("全局补充风格要求").font(.system(size: 13, weight: .semibold))
                DebouncedTextField(
                    placeholder: "补充风格要求（例如：先报阻塞点与待拍板事项）",
                    externalText: personas.stylePrompt,
                    scope: 0
                ) { prompt in
                    bridge.send(.setBulletinStyle(prompt: prompt))
                }
                .textFieldStyle(.roundedBorder)
                .accessibilityIdentifier("sonori.settings.persona.stylePrompt")
            }
        }
    }
}
