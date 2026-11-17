import OSLog
import SwiftUI

public struct GeminiDecisionTriageBar: View {
    private static let logger = Logger(subsystem: "com.sonori.agentvoice", category: "DecisionTriage")

    public let bridge: SonoriBridge
    public let settings: BulletinSettingsSnapshot
    @State private var isEditingKey = false
    @State private var keyDraft = ""
    @State private var credentialError: String?

    public init(bridge: SonoriBridge, settings: BulletinSettingsSnapshot) {
        self.bridge = bridge
        self.settings = settings
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Divider().padding(.vertical, 2)
            Toggle(
                "云端智能预分诊（Gemini Decision API）",
                isOn: Binding(
                    get: { settings.decisionTriageEnabled },
                    set: { enabled in
                        bridge.send(.setDecisionTriageEnabled(enabled))
                        if enabled && !settings.geminiDecisionKeyConfigured {
                            isEditingKey = true
                            credentialError = nil
                        }
                    }
                )
            )
            .accessibilityIdentifier("sonori.settings.announce.decisionTriage")

            Text("开启且已配置 Gemini Key 时先以 1.5s 超时裁决切入角与脉络裁剪；超时或关闭时自动 0ms 本地判定")
                .font(.system(size: 13))
                .foregroundStyle(.secondary)

            HStack(spacing: 8) {
                Text(
                    settings.geminiDecisionKeyConfigured
                        ? "Gemini 密钥已就绪（\(settings.geminiDecisionStatusText)）"
                        : "未配置 Gemini API Key（复用 Gemini 密钥槽）"
                )
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(settings.geminiDecisionKeyConfigured ? Color.green : .secondary)
                .accessibilityIdentifier("sonori.settings.announce.decisionKeyStatus")

                Spacer()

                Button(
                    isEditingKey
                        ? "收起密钥"
                        : (settings.geminiDecisionKeyConfigured ? "更换密钥" : "配置密钥")
                ) {
                    isEditingKey.toggle()
                    keyDraft = ""
                    credentialError = nil
                }
                .controlSize(.regular)
                .accessibilityIdentifier("sonori.settings.announce.decisionKey")

                if settings.geminiDecisionKeyConfigured {
                    Button("清除") {
                        performCredentialAction(.deleteVoiceKey(provider: .gemini)) {
                            isEditingKey = false
                            keyDraft = ""
                        }
                    }
                    .controlSize(.regular)
                }
            }

            if isEditingKey {
                HStack(spacing: 8) {
                    SecureField("输入 Gemini API Key", text: $keyDraft)
                        .textFieldStyle(.roundedBorder)
                        .controlSize(.regular)
                    Button("保存") {
                        performCredentialAction(.saveVoiceKey(provider: .gemini, secret: keyDraft)) {
                            isEditingKey = false
                            keyDraft = ""
                        }
                    }
                    .controlSize(.regular)
                }
                if let credentialError {
                    Text(credentialError)
                        .font(.system(size: 11))
                        .foregroundStyle(.red)
                        .accessibilityIdentifier("sonori.settings.announce.decisionKeyError")
                }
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
            Self.logger.error("Gemini credential action failed: \(message, privacy: .public)")
            credentialError = message
        }
    }
}

public struct BulletinSettingsSection: View {
    public let bridge: SonoriBridge
    public let settings: BulletinSettingsSnapshot
    public let summaryProvider: SummaryProvider

    public init(bridge: SonoriBridge, settings: BulletinSettingsSnapshot, summaryProvider: SummaryProvider) {
        self.bridge = bridge
        self.settings = settings
        self.summaryProvider = summaryProvider
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
            Divider().padding(.vertical, 4)
            Text("静音简报与屏幕便签").font(.system(size: 15, weight: .semibold))

            Picker(
                "撰稿引擎",
                selection: Binding(get: { summaryProvider }, set: { bridge.send(.selectSummaryProvider($0)) })
            ) {
                ForEach(SummaryProvider.allCases, id: \.self) { Text($0.title).tag($0) }
            }
            .accessibilityIdentifier("sonori.settings.announce.summaryProvider")

            Picker("播报模式", selection: Binding(get: { settings.mode }, set: { bridge.send(.setBroadcastMode($0)) })) {
                ForEach(BroadcastMode.allCases, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented).accessibilityIdentifier("sonori.settings.announce.broadcastMode")

            Picker("展现位置", selection: Binding(get: { settings.surface }, set: { bridge.send(.setBulletinSurface($0)) })) {
                ForEach(BulletinSurface.allCases, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented).accessibilityIdentifier("sonori.settings.announce.bulletinSurface")

            if settings.surface == .cornerStack {
                HStack(spacing: 6) {
                    Text("停靠角落").font(.system(size: 13)).foregroundStyle(.secondary)
                    Spacer()
                    ForEach(ScreenCorner.allCases, id: \.self) { corner in
                        let sel = settings.anchor == .preset(corner: corner)
                        Button(corner.title) { bridge.send(.setBulletinAnchor(.preset(corner: corner))) }
                            .controlSize(.regular)
                            .font(.system(size: 13, weight: sel ? .semibold : .regular))
                            .accessibilityValue(sel ? "已选中" : "未选中")
                            .accessibilityAddTraits(sel ? .isSelected : [])
                    }
                }
            }

            Picker("同屏便签上限", selection: Binding(get: { settings.capacity }, set: { bridge.send(.setBulletinCapacity($0)) })) {
                ForEach(BulletinCapacity.allCases, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented).accessibilityIdentifier("sonori.settings.announce.bulletinCapacity")

            HStack(spacing: 8) {
                Text("播报风格：\(settings.currentStyleTitle)")
                    .font(.system(size: 13))
                Spacer()
                Button("前往播报风格设置…") {
                    bridge.send(.selectSettingsTab(.personas))
                }
                .controlSize(.regular)
                .accessibilityIdentifier("sonori.settings.announce.openStyleSettings")
            }

            GeminiDecisionTriageBar(bridge: bridge, settings: settings)
        }
    }
}
