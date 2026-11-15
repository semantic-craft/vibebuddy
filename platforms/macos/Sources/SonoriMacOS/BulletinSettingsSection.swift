import SwiftUI

public struct GeminiDecisionTriageBar: View {
    @ObservedObject public var bridge: SonoriBridge
    public let settings: BulletinSettingsSnapshot
    @State private var isEditingKey = false
    @State private var keyDraft = ""
    @Environment(\.colorScheme) private var colorScheme

    public init(bridge: SonoriBridge, settings: BulletinSettingsSnapshot) {
        self.bridge = bridge
        self.settings = settings
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Toggle(
                "云端智能预分诊（Gemini Decision API）",
                isOn: Binding(
                    get: { settings.decisionTriageEnabled },
                    set: { enabled in
                        bridge.send(.setDecisionTriageEnabled(enabled))
                        if enabled && !settings.geminiDecisionKeyConfigured {
                            isEditingKey = true
                        }
                    }
                )
            )
            .accessibilityIdentifier("sonori.settings.announce.decisionTriage")

            Text("开启且已配置 Gemini Key 时先以 1.5s 超时裁决切入角与脉络裁剪；超时或关闭时自动 0ms 本地判定")
                .font(.system(size: 11))
                .foregroundStyle(.secondary)

            HStack(spacing: 8) {
                Text(
                    settings.geminiDecisionKeyConfigured
                        ? "Gemini 密钥已就绪（\(settings.geminiDecisionStatusText)）"
                        : "未配置 Gemini API Key（复用 Gemini 密钥槽）"
                )
                .font(.system(size: 11, weight: .medium))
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
                }
                .controlSize(.small)
                .accessibilityIdentifier("sonori.settings.announce.decisionKey")

                if settings.geminiDecisionKeyConfigured {
                    Button("清除") {
                        _ = try? bridge.dispatchCredentialAction(.deleteVoiceKey(provider: .gemini))
                        isEditingKey = false
                    }
                    .controlSize(.small)
                }
            }

            if isEditingKey {
                HStack(spacing: 8) {
                    SecureField("输入 Gemini API Key", text: $keyDraft)
                        .textFieldStyle(.roundedBorder)
                        .controlSize(.small)
                    Button("保存") {
                        let trimmed = keyDraft.trimmingCharacters(in: .whitespacesAndNewlines)
                        guard !trimmed.isEmpty else { return }
                        _ = try? bridge.dispatchCredentialAction(.saveVoiceKey(provider: .gemini, secret: trimmed))
                        isEditingKey = false
                        keyDraft = ""
                    }
                    .controlSize(.small)
                    .disabled(keyDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                .fill(CalmNativeTheme.Surface.card(colorScheme))
        )
    }
}

public struct BulletinSettingsSection: View {
    @ObservedObject public var bridge: SonoriBridge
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
                            .controlSize(.regular).font(.system(size: 13, weight: sel ? .semibold : .regular))
                    }
                }
            }

            Picker("同屏便签上限", selection: Binding(get: { settings.capacity }, set: { bridge.send(.setBulletinCapacity($0)) })) {
                ForEach(BulletinCapacity.allCases, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented).accessibilityIdentifier("sonori.settings.announce.bulletinCapacity")

            HStack(spacing: 6) {
                ForEach(settings.styleChips) { chip in
                    Button(chip.title) { bridge.send(.setBulletinStyle(preset: chip.preset, prompt: settings.stylePrompt)) }
                        .controlSize(.regular).font(.system(size: 13, weight: chip.isSelected ? .semibold : .regular))
                }
            }
            .accessibilityIdentifier("sonori.settings.announce.bulletinStyle")

            TextField(
                "自定义文风提示词（例如：先说阻塞点与待拍板事项）",
                text: Binding(get: { settings.stylePrompt }, set: { bridge.send(.setBulletinStyle(preset: .custom, prompt: $0)) })
            )
            .textFieldStyle(.roundedBorder).accessibilityIdentifier("sonori.settings.announce.bulletinPrompt")

            GeminiDecisionTriageBar(bridge: bridge, settings: settings)
        }
    }
}
