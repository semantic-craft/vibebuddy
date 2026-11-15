import SwiftUI

public struct ShellSettingsViewModel: Equatable, Sendable {
    public let windowSize: CGSize = CalmNativeTheme.Size.settingsWindow
    public let sidebarWidth: CGFloat = CalmNativeTheme.Size.settingsSidebarWidth
    public let activeTab: SettingsTabId
    public let sidebarItems: [SettingsSidebarItemSnapshot]
    public let general: GeneralSettingsSnapshot
    public let platforms: PlatformsSettingsSnapshot
    public let inspectedPlatform: PlatformDetailSettingSnapshot?
    public let voices: VoicesSettingsSnapshot
    public let personas: PersonasSettingsSnapshot
    public let announce: AnnounceSettingsSnapshot
    public let status: StatusSettingsSnapshot
    public let about: AboutSettingsSnapshot
    public let filteredEvidence: [PlatformEvidenceRowSnapshot]

    public init(snapshot: ShellSettingsSnapshot) {
        self.activeTab = snapshot.activeTab
        self.sidebarItems = snapshot.sidebarItems
        self.general = snapshot.general
        self.platforms = snapshot.platforms
        if let id = snapshot.platforms.inspectedPlatformId {
            self.inspectedPlatform = snapshot.platforms.items.first(where: { $0.id == id })
        } else {
            self.inspectedPlatform = nil
        }
        self.voices = snapshot.voices
        self.personas = snapshot.personas
        self.announce = snapshot.announce
        self.status = snapshot.status
        self.about = snapshot.about
        self.filteredEvidence = snapshot.status.platformEvidence.filter { row in
            switch snapshot.status.activeFilter {
            case .all:
                return true
            case .inconsistent:
                return row.enabled && row.link.state == "unlinked"
            case .overLimit:
                return row.receivedReports > snapshot.status.maxReportsPerSession
            case .unknown:
                return !row.enabled
            }
        }
    }
}

public struct ShellSettingsView: View {
    public let bridge: SonoriBridge
    @ObservedObject private var store: SurfaceStore<ShellSettingsSurfaceState>
    @State private var editingKeyProvider: VoiceProviderId?
    @State private var apiKeyDraft: String = ""
    @Environment(\.colorScheme) private var colorScheme

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
        self._store = ObservedObject(wrappedValue: bridge.settingsStore)
    }

    public var body: some View {
        let vm = ShellSettingsViewModel(snapshot: store.value.settings)
        HStack(spacing: 0) {
            sidebarColumn(vm: vm)
            Divider().opacity(CalmNativeTheme.Opacity.border)
            ScrollView {
                VStack(alignment: .leading, spacing: CalmNativeTheme.Space.lg) {
                    switch vm.activeTab {
                    case .general:
                        generalPane(vm: vm)
                    case .platforms:
                        platformsPane(vm: vm)
                    case .voices:
                        voicesPane(vm: vm)
                    case .personas:
                        personasPane(vm: vm)
                    case .announce:
                        announcePane(vm: vm)
                    case .status:
                        statusPane(vm: vm)
                    case .about:
                        AboutSettingsView(bridge: bridge)
                    }
                }
                .padding(CalmNativeTheme.Space.xl)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .frame(minWidth: vm.windowSize.width, minHeight: vm.windowSize.height)
        .background(CalmNativeTheme.Surface.canvas(colorScheme))
        .accessibilityIdentifier("sonori.settings")
    }

    private func sidebarColumn(vm: ShellSettingsViewModel) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(vm.sidebarItems, id: \.id) { item in
                Button {
                    bridge.send(.selectSettingsTab(item.id))
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: item.sfSymbol)
                            .font(.system(size: 12))
                            .frame(width: 16)
                        Text(item.title)
                            .font(.system(size: 13, weight: item.isSelected ? .semibold : .regular))
                        Spacer()
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 7)
                    .background(
                        RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base)
                            .fill(Color.primary.opacity(item.isSelected ? CalmNativeTheme.Opacity.selected : 0))
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("sonori.settings.tab.\(item.id.rawValue)")
                .accessibilityValue(item.isSelected ? "已选中" : "未选中")
            }
            Spacer()
        }
        .padding(CalmNativeTheme.Space.sm)
        .frame(width: vm.sidebarWidth)
    }

    private func generalPane(vm: ShellSettingsViewModel) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            Text("通用设置").font(.system(size: 16, weight: .semibold))
            Toggle(
                "自动语音播报",
                isOn: Binding(
                    get: { vm.general.automaticSpeech },
                    set: { bridge.send(.setAutomaticSpeech($0)) }
                )
            )
            Toggle(
                "显示顶部通知胶囊",
                isOn: Binding(
                    get: { vm.general.showTopCapsule },
                    set: { bridge.send(.setShowTopCapsule($0)) }
                )
            )
            Toggle(
                "显示菜单栏铃铛图标",
                isOn: Binding(
                    get: { vm.general.showMenuBar },
                    set: { bridge.send(.setShowMenuBar($0)) }
                )
            )
            Toggle(
                "登录时自动启动 Sonori",
                isOn: Binding(
                    get: { vm.general.launchAtLogin },
                    set: { bridge.send(.setLaunchAtLogin($0)) }
                )
            )
            .accessibilityIdentifier("sonori.settings.general.launchAtLogin")
        }
    }

    @ViewBuilder
    private func platformsPane(vm: ShellSettingsViewModel) -> some View {
        if let platform = vm.inspectedPlatform {
            VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
                HStack(spacing: 10) {
                    Button("← 返回平台列表") {
                        bridge.send(.inspectSettingsPlatform(nil))
                    }
                    .controlSize(.small)
                    .accessibilityIdentifier("sonori.settings.platforms.back")
                    BrandTileView(spec: platform.brandTile, size: 24)
                    Text(platform.name).font(.system(size: 16, weight: .semibold))
                    Spacer()
                }
                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("平台默认声音").font(.system(size: 13, weight: .semibold))
                        Text("当前音色：\(platform.defaultVoiceId) · \(platform.linkLabel)")
                            .font(.system(size: 12))
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("展开声音抽屉") {
                        bridge.send(.selectLineupSpeaker(.platformSpeaker(platform.id)))
                    }
                    .controlSize(.small)
                    .accessibilityIdentifier("sonori.settings.platforms.openDrawer.\(platform.id)")
                    Button(platform.link.state == "hookInstalled" ? "卸载 Hook" : "安装 Hook") {
                        if platform.link.state == "hookInstalled" {
                            bridge.send(.uninstallPlatformHook(platformId: platform.id))
                        } else {
                            bridge.send(.installPlatformHook(platformId: platform.id))
                        }
                    }
                    .controlSize(.small)
                    .accessibilityIdentifier("sonori.settings.platforms.hook.\(platform.id)")
                }
                .padding(CalmNativeTheme.Space.md)
                .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg).fill(CalmNativeTheme.Surface.card(colorScheme)))

                if store.value.isVoiceDrawerOpen {
                    LineupVoiceDrawerView(bridge: bridge)
                }
            }
        } else {
            VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
                Text("平台来源与默认音色").font(.system(size: 16, weight: .semibold))
                ForEach(vm.platforms.items, id: \.id) { row in
                    HStack(spacing: 10) {
                        BrandTileView(spec: row.brandTile, size: 28)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(row.name).font(.system(size: 13, weight: .medium))
                            Text("\(row.linkLabel) · 默认音色 \(row.defaultVoiceId)")
                                .font(.system(size: 11))
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        Toggle(
                            "启用",
                            isOn: Binding(
                                get: { row.enabled },
                                set: { bridge.send(.setPlatformEnabled(platformId: row.id, enabled: $0)) }
                            )
                        )
                        .labelsHidden()
                        Button("配置") {
                            bridge.send(.inspectSettingsPlatform(row.id))
                        }
                        .controlSize(.small)
                        .accessibilityIdentifier("sonori.settings.platform.\(row.id)")
                    }
                    .padding(10)
                    .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg).fill(CalmNativeTheme.Surface.card(colorScheme)))
                }
            }
        }
    }

    private func voicesPane(vm: ShellSettingsViewModel) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            Text("语音服务商与摘要").font(.system(size: 16, weight: .semibold))
            HStack(spacing: 16) {
                Picker(
                    "摘要引擎",
                    selection: Binding(
                        get: { vm.voices.summaryProvider },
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
                        get: { vm.voices.summaryForm },
                        set: { bridge.send(.selectSummaryForm($0)) }
                    )
                ) {
                    ForEach(SummaryForm.allCases, id: \.self) { f in
                        Text(f.title).tag(f)
                    }
                }
            }
            GeminiDecisionTriageBar(bridge: bridge, settings: vm.announce.bulletin)
            ForEach(vm.voices.providers, id: \.provider) { card in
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
                            }
                            .controlSize(.small)
                            .accessibilityIdentifier("sonori.settings.voices.key.\(card.slug)")
                        }
                    }
                    if editingKeyProvider == card.provider {
                        HStack(spacing: 8) {
                            SecureField("输入 \(card.brandTile.label) API Key", text: $apiKeyDraft)
                                .textFieldStyle(.roundedBorder)
                                .controlSize(.small)
                            Button("保存") {
                                _ = try? bridge.dispatchCredentialAction(.saveVoiceKey(provider: card.provider, secret: apiKeyDraft))
                                editingKeyProvider = nil
                                apiKeyDraft = ""
                            }
                            .controlSize(.small)
                            Button("删除") {
                                _ = try? bridge.dispatchCredentialAction(.deleteVoiceKey(provider: card.provider))
                                editingKeyProvider = nil
                            }
                            .controlSize(.small)
                        }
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
        }
    }

    private func personasPane(vm: ShellSettingsViewModel) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            VStack(alignment: .leading, spacing: 4) {
                Text("播报风格").font(.system(size: 16, weight: .semibold))
                Text("纪实文体决定客观体裁，角色口吻赋予鲜明人设；同一风格同时驱动语音口播与屏幕便签。")
                    .font(.system(size: 13))
                    .foregroundStyle(.secondary)
            }
            ForEach(vm.personas.styleGroups) { group in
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
                TextField(
                    "补充风格要求（例如：先报阻塞点与待拍板事项）",
                    text: Binding(
                        get: { vm.personas.stylePrompt },
                        set: { bridge.send(.setBulletinStyle(prompt: $0)) }
                    )
                )
                .textFieldStyle(.roundedBorder)
                .accessibilityIdentifier("sonori.settings.persona.stylePrompt")
            }
        }
    }

    private func announcePane(vm: ShellSettingsViewModel) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
            Text("播报规则与时段").font(.system(size: 16, weight: .semibold))
            Text("与 Antigravity 原生体验一致：所有智能体均不播放回合开始音，仅在会话结束或等待你确认时播报项目名与简洁摘要。")
                .font(.system(size: 12))
                .foregroundStyle(.secondary)
            Toggle("会话结束或需确认时播报", isOn: Binding(get: { vm.announce.announcesTurnFinish }, set: { bridge.send(.setAnnouncesTurnFinish($0)) }))
            Toggle(
                "启用免打扰时段（\(vm.announce.quietHoursStart):00 - \(vm.announce.quietHoursEnd):00）",
                isOn: Binding(
                    get: { vm.announce.quietHoursEnabled },
                    set: { bridge.send(.setQuietHours(enabled: $0, startHour: vm.announce.quietHoursStart, endHour: vm.announce.quietHoursEnd)) }
                )
            )
            Picker(
                "播报前缀",
                selection: Binding(
                    get: { vm.announce.prefixMode },
                    set: { bridge.send(.setPrefixMode(mode: $0, customPrefix: vm.announce.customPrefix)) }
                )
            ) {
                ForEach(PrefixMode.allCases, id: \.self) { mode in
                    Text(mode.rawValue).tag(mode)
                }
            }
            .pickerStyle(.segmented)
            TextField(
                "自定义前缀文案",
                text: Binding(
                    get: { vm.announce.customPrefix },
                    set: { bridge.send(.setPrefixMode(mode: vm.announce.prefixMode, customPrefix: $0)) }
                )
            )
            .textFieldStyle(.roundedBorder)
            BulletinSettingsSection(
                bridge: bridge,
                settings: vm.announce.bulletin,
                summaryProvider: vm.voices.summaryProvider
            )
        }
    }

    private func statusPane(vm: ShellSettingsViewModel) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            Text("系统状态与诊断").font(.system(size: 16, weight: .semibold))
            HStack(spacing: 12) {
                Text("收件箱保留 \(vm.status.retainedReportsCount) 条")
                Text("会话上限 \(vm.status.maxSessionsLimit)")
                Text("单会话上限 \(vm.status.maxReportsPerSession)")
                Text(vm.status.boundHookPort.map { "监听端口 127.0.0.1:\($0)" } ?? "本地监听未绑定")
            }
            .font(.system(size: 12, weight: .medium).monospacedDigit())
            if let error = vm.status.lastError, !error.isEmpty {
                HStack(spacing: 8) {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .foregroundStyle(.red)
                    Text(error)
                        .font(.system(size: 12))
                        .foregroundStyle(.red)
                        .textSelection(.enabled)
                }
                .padding(8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base).fill(CalmNativeTheme.Surface.card(colorScheme)))
                .accessibilityIdentifier("sonori.settings.status.lastError")
            }
            Picker(
                "筛选",
                selection: Binding(get: { vm.status.activeFilter }, set: { bridge.send(.selectStatusFilter($0)) })
            ) {
                ForEach(StatusFilterId.allCases, id: \.self) { f in
                    Text(f.rawValue).tag(f)
                }
            }
            .pickerStyle(.segmented)
            ForEach(vm.filteredEvidence, id: \.platformId) { row in
                HStack {
                    Text(row.platformName).font(.system(size: 12, weight: .semibold))
                    Spacer()
                    Text(row.healthStatus).font(.system(size: 11)).foregroundStyle(.secondary)
                    Text("已收 \(row.receivedReports) 条").font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary)
                }
                .padding(8)
                .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base).fill(CalmNativeTheme.Surface.card(colorScheme)))
            }
        }
    }
}
