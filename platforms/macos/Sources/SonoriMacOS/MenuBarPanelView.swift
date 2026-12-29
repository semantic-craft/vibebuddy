import AppKit

public final class MenuBarPanelView: SurfaceStack {
    private let bridge: SonoriBridge
    private let personaStrip: PersonaChipStrip
    private let onCopyExcerpt: (String) -> Void
    private let onQuit: () -> Void
    private let open: (ShellWindowId) -> Void
    private let navigate: (ShellWindowId, HostIntent) -> Void

    public init(
        bridge: SonoriBridge,
        surface: MenuBarPanelSurfaceState? = nil,
        onCopyExcerpt: @escaping (String) -> Void = { _ in },
        onQuit: @escaping () -> Void = {},
        onOpenShellWindow: ((ShellWindowId) -> Void)? = nil,
        onNavigate: ((ShellWindowId, HostIntent) -> Void)? = nil
    ) {
        self.bridge = bridge
        self.onCopyExcerpt = onCopyExcerpt
        self.onQuit = onQuit
        open = onOpenShellWindow ?? { bridge.send(.openWindow($0)) }
        navigate = onNavigate ?? { _, intent in bridge.send(intent) }
        personaStrip = PersonaChipStrip {
            bridge.send(.setGlobalPersona($0 == "standard" ? nil : $0))
        }
        super.init(gap: 10, inset: MenuBarPanel.panelPadding)
        decorate(CalmNativeTheme.Surface.canvas, radius: 12, border: .separatorColor)
        render(surface ?? bridge.menuBarPanelStore.value)
    }

    func render(_ surface: MenuBarPanelSurfaceState) {
        let bridge = self.bridge
        let open = self.open
        let navigate = self.navigate
        let vm = MenuBarPanelViewModel(surface: surface)
        var views: [NSView] = [menuHeader(vm, state: surface.menuBar.bellState)]
        if let pill = surface.menuBar.updatePill {
            let content = row([symbol("arrow.down.circle.fill", color: pill.isReadyToInstall ? .systemGreen : .controlAccentColor),
                               label(pill.title, 12), spring(), label(pill.actionLabel, 11), symbol("chevron.right", size: 10)])
            let update = rowButton(content, pill.title, pill.axId) {
                navigate(.settings, .openSettingsTo(tab: .about, platformId: nil))
            }
            update.setAccessibilityValue(pill.actionLabel)
            views.append(update)
        }
        views.append(row(BroadcastMode.allCases.map { mode in
            chip(mode.title, "sonori.menu.mode.\(mode.rawValue)", selected: mode == surface.menuBar.broadcastMode) {
                bridge.send(.setBroadcastMode(mode))
            }
        }, gap: 6, equal: true))
        views.append(nowPlaying(vm, snapshot: surface.nowPlaying, bridge: bridge))
        let manage = button("管理…", "sonori.persona.settings") {
            navigate(.settings, .openSettingsTo(tab: .personas, platformId: nil))
        }
        manage.isBordered = false
        views.append(row([heading("播报风格", 13), spring(), manage]))
        personaStrip.update(surface.menuBar.personaChips ?? [])
        views.append(personaStrip.scroll)
        views.append(deliveries(vm, bridge: bridge, copy: onCopyExcerpt) { platform, speaker in
            navigate(.lineup, .openLineupTo(platformId: platform))
            bridge.send(.selectLineupSpeaker(speaker))
        })
        views.append(divider())
        views.append(row([
            button("阵容 ⌘L", vm.lineupButtonIdentifier) { open(.lineup) },
            button("设置 ⌘,", vm.settingsButtonIdentifier) { open(.settings) }
        ], equal: true))
        let quiet = button(vm.isQuietActive ? "✓ 勿扰 ⇧⌘D" : "勿扰 ⇧⌘D") { bridge.send(.toggleQuiet(!vm.isQuietActive)) }
        let quit = button("退出 ⌘Q", vm.quitButtonIdentifier, action: onQuit)
        quiet.isBordered = false
        quit.isBordered = false
        views.append(row([quiet, spring(), quit]))
        setContent(views)
    }
}
