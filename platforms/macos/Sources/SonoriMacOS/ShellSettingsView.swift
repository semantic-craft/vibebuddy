import AppKit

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

public final class ShellSettingsView: SurfaceStack {
    public let bridge: SonoriBridge
    private let sidebar = SurfaceStack(gap: 4, inset: 8)
    private let page = SurfaceStack(gap: 12, inset: 20)
    private var previous: ShellSettingsSurfaceState?
    private var expandedPlatform: String?
    private var voices: VoicesSettingsPane?
    private var announce: AnnounceSettingsPane?
    private var prompt: DebouncedTextField?
    private var about: AboutSettingsView?
    private var drawer: LineupVoiceDrawerView?

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
        super.init(gap: 0, fill: CalmNativeTheme.Surface.canvas)
        sidebar.decorate(CalmNativeTheme.Surface.card, radius: 0)
        sidebar.sized(width: CalmNativeTheme.Size.settingsSidebarWidth)
        setContent([columns([sidebar, column([ErrorRegion(bridge: bridge), scrolling(page)], gap: 0)])])
        observe(bridge.settingsStore) { [weak self] in self?.render($0) }
        observe(bridge.loginItemStore) { [weak self] _ in self?.refreshGeneral() }
        observe(bridge.mobileSyncStore) { [weak self] _ in self?.refreshGeneral() }
    }

    private func refreshGeneral() {
        guard let vm = previous?.viewModel, vm.activeTab == .general else { return }
        page.setContent(generalSettings(vm.general, bridge: bridge))
    }

    private func render(_ surface: ShellSettingsSurfaceState) {
        let bridge = self.bridge
        let vm = surface.viewModel
        let old = previous?.viewModel
        let changedTab = old?.activeTab != vm.activeTab
        if changedTab {
            voices = nil
            announce = nil
            prompt = nil
            about = nil
            expandedPlatform = nil
            drawer = nil
        }
        if old?.sidebarItems != vm.sidebarItems {
            let items: [NSView] = vm.sidebarItems.map { item in
                let color: NSColor = item.isSelected ? .controlAccentColor : .labelColor
                let content = row([symbol(item.sfSymbol, color: color, size: 14),
                                   label(item.title, 13, item.isSelected ? .semibold : .regular, color: color),
                                   spring()], inset: 8)
                if item.isSelected { content.decorate(color.withAlphaComponent(0.15)) }
                return rowButton(content, item.title, "sonori.settings.tab.\(item.id.rawValue)", selected: item.isSelected) {
                    bridge.send(.selectSettingsTab(item.id))
                }
            }
            sidebar.setContent(items + [spring()])
        }
        previous = surface
        switch vm.activeTab {
        case .general:
            if changedTab || old?.general != vm.general { refreshGeneral() }
        case .platforms:
            if expandedPlatform != vm.inspectedPlatform?.id { expandedPlatform = nil }
            renderPlatforms(surface)
        case .voices:
            let pane = voices ?? VoicesSettingsPane(bridge: bridge)
            voices = pane
            pane.render(vm.voices, bulletin: vm.announce.bulletin)
            page.setContent([pane])
        case .personas:
            let field = prompt ?? DebouncedTextField("补充风格要求（例如：先报阻塞点与待拍板事项）", vm.personas.stylePrompt,
                                                      "sonori.settings.persona.stylePrompt") {
                bridge.send(.setBulletinStyle(prompt: $0))
            }
            prompt = field
            field.sync(vm.personas.stylePrompt)
            if changedTab || old?.personas.styleGroups != vm.personas.styleGroups {
                page.setContent(personaSettings(vm.personas, bridge: bridge) + [field])
            }
        case .announce:
            let pane = announce ?? AnnounceSettingsPane(bridge: bridge)
            announce = pane
            pane.render(vm.announce, provider: vm.voices.summaryProvider)
            page.setContent([pane])
        case .status:
            page.setContent(StatusSettingsPane.content(vm, bridge: bridge))
        case .about:
            let pane = about ?? AboutSettingsView(bridge: bridge)
            about = pane
            page.setContent([pane])
        }
        if changedTab { page.scrollPageToTop() }
    }

    private func renderPlatforms(_ surface: ShellSettingsSurfaceState) {
        let vm = surface.viewModel
        let bridge = self.bridge
        guard let platform = vm.inspectedPlatform else {
            drawer = nil
            page.setContent(platformList(vm.platforms, bridge: bridge))
            return
        }
        let target = SpeakerIdentity.platformSpeaker(platform.id)
        let show = expandedPlatform == platform.id && surface.isVoiceDrawerOpen && surface.voiceDrawerTarget == target
        var views = platformDetails(platform, bridge: bridge, expanded: show) { [weak self] in
            guard let self else { return }
            self.expandedPlatform = show ? nil : platform.id
            bridge.send(show ? .closeVoiceDrawer : .selectLineupSpeaker(target))
            self.renderPlatforms(bridge.settingsStore.value)
        }
        if show {
            let embedded = drawer ?? LineupVoiceDrawerView(bridge: bridge, isEmbedded: true)
            drawer = embedded
            views.append(embedded)
        } else {
            drawer = nil
        }
        page.setContent(views)
    }
}
