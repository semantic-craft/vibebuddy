import SwiftUI

struct GeneralSettingsPane: View {
    let bridge: SonoriBridge
    let general: GeneralSettingsSnapshot
    @Environment(\.colorScheme) private var colorScheme

    private var mobileSync: MobileSyncSurfaceState { bridge.mobileSyncStore.value }
    private var loginItem: LoginItemSurfaceState { bridge.loginItemStore.value }

    private var loginItemCaption: String {
        if !loginItem.message.isEmpty {
            return loginItem.message
        }
        if loginItem.state == .needsApproval {
            return loginItem.state.label
        }
        if !loginItem.registrationAllowed {
            return "请将 VibeBuddy 安装到 Applications 目录后启用登录时启动。"
        }
        return loginItem.state.label
    }

    var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            Text("通用设置").font(.system(size: 16, weight: .semibold))
            Toggle(
                "自动语音播报",
                isOn: Binding(
                    get: { general.automaticSpeech },
                    set: { bridge.send(.setAutomaticSpeech($0)) }
                )
            )
            .accessibilityIdentifier("sonori.settings.automatic")
            Toggle(
                "显示顶部通知胶囊",
                isOn: Binding(
                    get: { general.showTopCapsule },
                    set: { bridge.send(.setShowTopCapsule($0)) }
                )
            )
            .accessibilityIdentifier("sonori.settings.capsule")
            Toggle(
                "显示菜单栏铃铛图标",
                isOn: Binding(
                    get: { general.showMenuBar },
                    set: { bridge.send(.setShowMenuBar($0)) }
                )
            )
            .accessibilityIdentifier("sonori.settings.hideMenuBar")
            VStack(alignment: .leading, spacing: CalmNativeTheme.Space.xs) {
                Toggle(
                    "登录时自动启动 VibeBuddy",
                    isOn: Binding(
                        get: { loginItem.state == .enabled },
                        set: { bridge.setLaunchAtLogin($0) }
                    )
                )
                .disabled(loginItem.busy || (!loginItem.registrationAllowed && loginItem.state == .off))
                .accessibilityIdentifier("sonori.settings.itemToggle")

                if !loginItem.registrationAllowed || loginItem.state == .needsApproval || !loginItem.message.isEmpty {
                    HStack(spacing: CalmNativeTheme.Space.sm) {
                        Text(loginItemCaption)
                            .font(.system(size: 12))
                            .foregroundStyle(
                                loginItem.state == .needsApproval
                                    ? CalmNativeTheme.Surface.caution(colorScheme)
                                    : .secondary
                            )
                            .accessibilityIdentifier("vibebuddy.settings.loginItemStatus")
                        if loginItem.state == .needsApproval {
                            Spacer()
                            Button("打开登录项设置") {
                                bridge.loginItemController.openSettings()
                            }
                            .controlSize(.small)
                            .accessibilityIdentifier("vibebuddy.settings.openLoginItems")
                        }
                    }
                }
            }

            Divider().opacity(CalmNativeTheme.Opacity.border)

            VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
                Toggle(
                    "同步播报到我的 iPhone（iCloud）",
                    isOn: Binding(
                        get: { mobileSync.isEnabled },
                        set: { bridge.setMobileSyncEnabled($0) }
                    )
                )
                .disabled(!mobileSync.isAvailable)
                .accessibilityIdentifier("vibebuddy.settings.mobileSyncToggle")

                HStack(spacing: CalmNativeTheme.Space.sm) {
                    Text(mobileSync.statusText)
                        .font(.system(size: 12))
                        .foregroundStyle(.secondary)
                        .accessibilityIdentifier("vibebuddy.settings.mobileSyncStatus")
                    Spacer()
                    Button("发送测试播报") {
                        bridge.send(.sendTestMobileBroadcast)
                    }
                    .controlSize(.small)
                    .disabled(!mobileSync.isAvailable || !mobileSync.isEnabled)
                    .accessibilityIdentifier("vibebuddy.settings.mobileSyncTestButton")
                }
            }
            .padding(CalmNativeTheme.Space.md)
            .background(
                RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                    .fill(CalmNativeTheme.Surface.card(colorScheme))
            )
        }
    }
}

struct PlatformsSettingsPane: View {
    let bridge: SonoriBridge
    let platforms: PlatformsSettingsSnapshot
    let inspectedPlatform: PlatformDetailSettingSnapshot?
    let isVoiceDrawerOpen: Bool
    let voiceDrawerTarget: SpeakerIdentity?
    @State private var expandedPlatformDrawerId: String?
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        if let platform = inspectedPlatform {
            PlatformDetailPane(
                bridge: bridge,
                platform: platform,
                showsEmbeddedDrawer: showsDrawer(for: platform.id),
                onBack: {
                    expandedPlatformDrawerId = nil
                    bridge.send(.inspectSettingsPlatform(nil))
                },
                onToggleDrawer: {
                    if showsDrawer(for: platform.id) {
                        expandedPlatformDrawerId = nil
                        bridge.send(.closeVoiceDrawer)
                    } else {
                        expandedPlatformDrawerId = platform.id
                        bridge.send(.selectLineupSpeaker(.platformSpeaker(platform.id)))
                    }
                }
            )
            .onChange(of: inspectedPlatform?.id) { _, nextId in
                if expandedPlatformDrawerId != nextId {
                    expandedPlatformDrawerId = nil
                }
            }
        } else {
            VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
                Text("平台来源与默认音色").font(.system(size: 16, weight: .semibold))
                ForEach(platforms.items, id: \.id) { row in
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
                            expandedPlatformDrawerId = nil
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

    private func showsDrawer(for platformId: String) -> Bool {
        expandedPlatformDrawerId == platformId
            && isVoiceDrawerOpen
            && voiceDrawerTarget == .platformSpeaker(platformId)
    }
}

private struct PlatformDetailPane: View {
    let bridge: SonoriBridge
    let platform: PlatformDetailSettingSnapshot
    let showsEmbeddedDrawer: Bool
    let onBack: () -> Void
    let onToggleDrawer: () -> Void
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            HStack(spacing: 10) {
                Button("← 返回平台列表", action: onBack)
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
                Button(showsEmbeddedDrawer ? "收起声音抽屉" : "展开声音抽屉", action: onToggleDrawer)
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

            if showsEmbeddedDrawer {
                LineupVoiceDrawerView(bridge: bridge, isEmbedded: true)
                    .clipShape(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg))
            }
        }
    }
}
