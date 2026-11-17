import SwiftUI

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

public struct LineupWallView: View {
    public let bridge: SonoriBridge
    @FocusState private var isSearchFocused: Bool
    @Environment(\.colorScheme) private var colorScheme

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
    }

    public var body: some View {
        let vm = bridge.lineupStore.value.viewModel
        HStack(spacing: 0) {
            LineupSidebarView(bridge: bridge, vm: vm)
                .frame(width: vm.sidebarWidth)
            Divider().opacity(CalmNativeTheme.Opacity.border)
            VStack(alignment: .leading, spacing: 0) {
                if let errorMessage = bridge.lastErrorStore.value {
                    BridgeErrorBanner(message: errorMessage) {
                        bridge.clearError()
                    }
                    Divider().opacity(CalmNativeTheme.Opacity.border)
                }
                LineupSpeakerListColumn(
                    bridge: bridge,
                    vm: vm,
                    isSearchFocused: $isSearchFocused
                )
            }
            .frame(minWidth: CalmNativeTheme.Size.lineupCenterMinWidth, maxWidth: .infinity)
            if vm.isDrawerOpen {
                Divider().opacity(CalmNativeTheme.Opacity.border)
                LineupVoiceDrawerView(bridge: bridge)
                    .frame(width: vm.drawerWidth)
                    .transition(.move(edge: .trailing))
            }
        }
        .frame(minWidth: vm.windowSize.width, minHeight: vm.windowSize.height)
        .background(CalmNativeTheme.Surface.canvas(colorScheme))
        .onAppear {
            syncSearchFocusIfNeeded(vm.isSearchFocused)
        }
        .onChange(of: vm.isSearchFocused) { _, focused in
            syncSearchFocusIfNeeded(focused)
        }
    }

    private func syncSearchFocusIfNeeded(_ requested: Bool) {
        guard requested else { return }
        isSearchFocused = true
        bridge.send(.clearSearchFocus)
    }
}

private struct LineupSpeakerListColumn: View {
    let bridge: SonoriBridge
    let vm: LineupWallViewModel
    @FocusState.Binding var isSearchFocused: Bool
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: CalmNativeTheme.Space.md) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(vm.title)
                        .font(.system(size: 16, weight: .semibold))
                    Text(vm.subtitle)
                        .font(.system(size: 11))
                        .foregroundStyle(.secondary)
                }
                Spacer()
                DebouncedTextField(
                    placeholder: "搜索说话者或音色",
                    externalText: vm.searchQuery,
                    scope: 0
                ) { query in
                    bridge.send(.setLineupSearchQuery(query))
                }
                .focused($isSearchFocused)
                .textFieldStyle(.roundedBorder)
                .frame(width: CalmNativeTheme.Size.toolbarSearchWidth)
                .accessibilityIdentifier("sonori.lineup.search")
            }
            .padding(CalmNativeTheme.Space.md)

            HStack {
                Picker(
                    "状态",
                    selection: Binding(
                        get: { vm.lifecycleFilter },
                        set: { bridge.send(.setLineupLifecycleFilter($0)) }
                    )
                ) {
                    Text(vm.activeCountTitle).tag(LineupLifecycleFilter.active)
                    Text(vm.inactiveCountTitle).tag(LineupLifecycleFilter.inactive)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .frame(width: CalmNativeTheme.Size.lineupFilterWidth)
                .accessibilityIdentifier("sonori.lineup.lifecycle")

                Spacer()
                LineupStatusHeadlineLabel(store: bridge.statusHeadlineStore)
                Text(vm.pendingBadgeText)
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(Capsule().fill(Color.primary.opacity(0.06)))
            }
            .padding(.horizontal, CalmNativeTheme.Space.md)
            .padding(.bottom, CalmNativeTheme.Space.sm)

            Divider().opacity(CalmNativeTheme.Opacity.border)

            ScrollView {
                LazyVStack(spacing: CalmNativeTheme.Space.sm) {
                    ForEach(vm.speakers, id: \.identity) { card in
                        LineupSpeakerCardRowView(
                            card: card,
                            colorScheme: colorScheme,
                            onSelect: { bridge.send(.selectLineupSpeaker(card.identity)) },
                            onPreview: { bridge.send(.previewSpeaker(card.identity)) },
                            onToggleMute: { bridge.send(.setSpeakerMuted(speaker: card.identity, muted: $0)) }
                        )
                        .equatable()
                    }
                }
                .padding(CalmNativeTheme.Space.md)
            }
        }
    }
}

private struct LineupStatusHeadlineLabel: View {
    let store: SurfaceStore<String>

    var body: some View {
        Text(store.value)
            .font(.system(size: 11))
            .foregroundStyle(.secondary)
    }
}
