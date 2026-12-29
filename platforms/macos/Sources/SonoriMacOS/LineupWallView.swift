import AppKit

public struct LineupWallViewModel: Equatable, Sendable {
    public let windowSize = CalmNativeTheme.Size.lineupWindow
    public let sidebarWidth = CalmNativeTheme.Size.lineupSidebarWidth
    public let drawerWidth = CalmNativeTheme.Size.voiceDrawerWidth
    public let title: String
    public let subtitle: String
    public let selectedPlatformId: String?
    public let lifecycleFilter: LineupLifecycleFilter
    public let searchQuery: String
    public let isSearchFocused: Bool
    public let activeCountTitle: String
    public let inactiveCountTitle: String
    public let pendingBadgeText: String
    public let showsSetupProgressBanner: Bool
    public let connectedPlatformCount: Int
    public let totalPlatformCount: Int
    public let allSpeakersCount: Int
    public let platforms: [LineupPlatformRowSnapshot]
    public let speakers: [LineupSpeakerCardSnapshot]
    public let isDrawerOpen: Bool

    public init(snapshot: WorkbenchSnapshot) {
        self.init(snapshot: snapshot.lineupWall, isDrawerOpen: snapshot.voiceDrawer.isOpen)
    }

    public init(snapshot lw: LineupWallSnapshot, isDrawerOpen: Bool) {
        self.title = lw.windowTitle
        self.subtitle = lw.subtitle
        self.selectedPlatformId = lw.selectedPlatformId
        self.lifecycleFilter = lw.lifecycleFilter
        self.searchQuery = lw.searchQuery
        self.isSearchFocused = lw.isSearchFocused
        self.activeCountTitle = "使用中 (\(lw.activeSpeakerCount))"
        self.inactiveCountTitle = "不活跃 (\(lw.inactiveSpeakerCount))"
        self.pendingBadgeText = "队列 \(lw.pendingQueueCount)"
        let connected = lw.platforms.filter { $0.enabled && $0.link.state != "unlinked" }.count
        self.connectedPlatformCount = connected
        self.totalPlatformCount = lw.platforms.count
        self.showsSetupProgressBanner = connected < lw.platforms.count
        let enabledCount = lw.platforms.filter(\.enabled).reduce(0) { $0 + $1.speakerCount }
        self.allSpeakersCount = (enabledCount == 0 && lw.selectedPlatformId == nil) ? lw.speakers.count : enabledCount
        self.platforms = lw.platforms
        self.speakers = lw.speakers
        self.isDrawerOpen = isDrawerOpen
    }
}

public final class LineupWallView: SurfaceStack {
    public let bridge: SonoriBridge
    private let sidebar: LineupSidebarView
    private var speakerRows: [SpeakerIdentity: LineupSpeakerCardRowView] = [:]
    private let speakers = SurfaceStack(inset: 12)
    private let status = detail("", lines: 1)
    private let toolbar = SurfaceStack(inset: 12)
    private let search: DebouncedTextField
    private let drawerSlot = SurfaceStack(gap: 0)
    private let titleBlock = SurfaceStack(gap: 2)
    private let filter: NSSegmentedControl
    private let pendingBadge = SourceBadgeView()
    private var previous: LineupWallViewModel?

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
        sidebar = LineupSidebarView(bridge: bridge)
        let vm = bridge.lineupStore.value.viewModel
        search = DebouncedTextField("搜索说话者或音色", vm.searchQuery,
                                    "sonori.lineup.search") { bridge.send(.setLineupSearchQuery($0)) }
        filter = segments("状态", LineupLifecycleFilter.allCases, vm.lifecycleFilter, "sonori.lineup.lifecycle",
                          titleFor: { $0 == .active ? vm.activeCountTitle : vm.inactiveCountTitle }) {
            bridge.send(.setLineupLifecycleFilter($0))
        }
        super.init(gap: 0, fill: CalmNativeTheme.Surface.canvas)
        search.sized(width: CalmNativeTheme.Size.toolbarSearchWidth)
        let filters = row([filter.sized(width: CalmNativeTheme.Size.lineupFilterWidth), spring(), status, pendingBadge])
        toolbar.setContent([row([titleBlock, spring(), search]), filters])
        let center = column([ErrorRegion(bridge: bridge), toolbar, divider(), scrolling(speakers)], gap: 0)
        let side = scrolling(sidebar).sized(width: CalmNativeTheme.Size.lineupSidebarWidth)
        side.drawsBackground = true
        side.backgroundColor = CalmNativeTheme.Surface.card
        setContent([columns([side, center, drawerSlot])])
        observe(bridge.statusHeadlineStore) { [weak self] in self?.status.stringValue = $0 }
        observe(bridge.lineupStore) { [weak self] in self?.render($0.viewModel) }
    }

    private func render(_ vm: LineupWallViewModel) {
        let bridge = self.bridge
        if previous?.platforms != vm.platforms || previous?.selectedPlatformId != vm.selectedPlatformId ||
            previous?.allSpeakersCount != vm.allSpeakersCount {
            sidebar.update(vm)
        }
        titleBlock.setContent([heading(vm.title), detail(vm.subtitle, lines: 1)])
        search.sync(vm.searchQuery)
        for (index, lifecycle) in LineupLifecycleFilter.allCases.enumerated() {
            let title = lifecycle == .active ? vm.activeCountTitle : vm.inactiveCountTitle
            if filter.label(forSegment: index) != title { filter.setLabel(title, forSegment: index) }
            if lifecycle == vm.lifecycleFilter { filter.selectedSegment = index }
        }
        pendingBadge.update(vm.pendingBadgeText, overridden: false)
        if previous?.speakers != vm.speakers {
            var next: [SpeakerIdentity: LineupSpeakerCardRowView] = [:]
            let rows = vm.speakers.map { item in
                let existing = speakerRows[item.identity]
                existing?.update(item)
                let view = existing ?? LineupSpeakerCardRowView(item, bridge: bridge)
                next[item.identity] = view
                return view
            }
            speakerRows = next
            speakers.setContent(rows)
        }
        if previous?.isDrawerOpen != vm.isDrawerOpen {
            drawerSlot.setContent(vm.isDrawerOpen
                ? [LineupVoiceDrawerView(bridge: bridge).sized(width: vm.drawerWidth)]
                : [NSView().sized(width: 0)])
        }
        previous = vm
        if vm.isSearchFocused { focusSearch() }
    }

    public override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if previous?.isSearchFocused == true { focusSearch() }
    }

    private func focusSearch() {
        guard let window, window.makeFirstResponder(search) else { return }
        bridge.send(.clearSearchFocus)
    }
}
