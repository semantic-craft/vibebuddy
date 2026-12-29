import AppKit

@MainActor
func generalSettings(_ general: GeneralSettingsSnapshot, bridge: SonoriBridge) -> [NSView] {
    let login = bridge.loginItemStore.value
    let sync = bridge.mobileSyncStore.value
    var controls: [NSView] = [
        heading("通用设置"),
        toggle("自动语音播报", general.automaticSpeech, "sonori.settings.automatic") { bridge.send(.setAutomaticSpeech($0)) },
        toggle("显示顶部通知胶囊", general.showTopCapsule, "sonori.settings.capsule") { bridge.send(.setShowTopCapsule($0)) },
        toggle("显示菜单栏铃铛图标", general.showMenuBar, "sonori.settings.hideMenuBar") { bridge.send(.setShowMenuBar($0)) },
        toggle("登录时自动启动 VibeBuddy", login.state == .enabled, "sonori.settings.itemToggle",
               enabled: !login.busy && (login.registrationAllowed || login.state != .off)) { bridge.setLaunchAtLogin($0) }
    ]
    if !login.registrationAllowed || login.state == .needsApproval || !login.message.isEmpty {
        let fallback = login.state == .needsApproval || login.registrationAllowed
            ? login.state.label : "请将 VibeBuddy 安装到 Applications 目录后启用登录时启动。"
        var status: [NSView] = [
            label(login.message.isEmpty ? fallback : login.message,
                  color: login.state == .needsApproval ? CalmNativeTheme.Surface.caution : .secondaryLabelColor,
                  lines: 0, id: "vibebuddy.settings.loginItemStatus")
        ]
        if login.state == .needsApproval {
            status += [spring(), button("打开登录项设置", "vibebuddy.settings.openLoginItems") {
                bridge.loginItemController.openSettings()
            }]
        }
        controls.append(row(status))
    }
    controls += [divider(), card([
        toggle("同步播报到我的 iPhone（iCloud）", sync.isEnabled, "vibebuddy.settings.mobileSyncToggle",
               enabled: sync.isAvailable) { bridge.setMobileSyncEnabled($0) },
        row([detail(sync.statusText, id: "vibebuddy.settings.mobileSyncStatus"), spring(),
             button("发送测试播报", "vibebuddy.settings.mobileSyncTestButton", enabled: sync.isAvailable && sync.isEnabled) {
                 bridge.send(.sendTestMobileBroadcast)
             }])
    ])]
    return controls
}

@MainActor
func platformList(_ platforms: PlatformsSettingsSnapshot, bridge: SonoriBridge) -> [NSView] {
    [heading("平台来源与默认音色")] + platforms.items.map { item in
        let info = column([heading(item.name, 13), detail("\(item.linkLabel) · 默认音色 \(item.defaultVoiceId)")], gap: 2)
        let enable = toggle("启用", item.enabled) { bridge.send(.setPlatformEnabled(platformId: item.id, enabled: $0)) }
        enable.setAccessibilityLabel("启用 \(item.name)")
        return card([row([
            BrandTileView(spec: item.brandTile, size: 28), info, spring(), enable,
            button("配置", "sonori.settings.platform.\(item.id)") { bridge.send(.inspectSettingsPlatform(item.id)) }
        ])])
    }
}

@MainActor
func platformDetails(_ platform: PlatformDetailSettingSnapshot, bridge: SonoriBridge, expanded: Bool,
                     toggleDrawer: @escaping () -> Void) -> [NSView] {
    let installed = platform.link.state == "hookInstalled"
    let hook = button(installed ? "卸载 Hook" : "安装 Hook", "sonori.settings.platforms.hook.\(platform.id)") {
        if installed {
            let alert = NSAlert()
            alert.messageText = "卸载 \(platform.name) Hook？"
            alert.informativeText = "卸载后将停止通过此 Hook 接收回报。"
            alert.addButton(withTitle: "取消")
            alert.addButton(withTitle: "卸载")
            if alert.runModal() == .alertSecondButtonReturn {
                bridge.send(.uninstallPlatformHook(platformId: platform.id))
            }
        } else {
            bridge.send(.installPlatformHook(platformId: platform.id))
        }
    }
    let info = column([heading("平台默认声音", 13), detail("当前音色：\(platform.defaultVoiceId) · \(platform.linkLabel)")])
    return [
        row([button("← 返回平台列表", "sonori.settings.platforms.back") { bridge.send(.inspectSettingsPlatform(nil)) },
             BrandTileView(spec: platform.brandTile, size: 24), heading(platform.name), spring()]),
        card([row([info, spring(), button(expanded ? "收起声音抽屉" : "展开声音抽屉",
                                          "sonori.settings.platforms.openDrawer.\(platform.id)", action: toggleDrawer), hook])])
    ]
}
