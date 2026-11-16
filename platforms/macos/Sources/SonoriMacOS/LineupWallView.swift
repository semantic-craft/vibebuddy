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
    @ObservedObject private var store: SurfaceStore<LineupWallSurfaceState>
    @Environment(\.colorScheme) private var colorScheme

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
        self._store = ObservedObject(wrappedValue: bridge.lineupStore)
    }

    public var body: some View {
        let vm = LineupWallViewModel(snapshot: store.value.lineupWall, isDrawerOpen: store.value.isDrawerOpen)
        HStack(spacing: 0) {
            sidebarColumn(vm: vm)
                .frame(width: vm.sidebarWidth)
            Divider().opacity(CalmNativeTheme.Opacity.border)
            speakerListColumn(vm: vm)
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
        .accessibilityIdentifier("lineup")
    }

    private func sidebarColumn(vm: LineupWallViewModel) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
                if vm.showsSetupProgressBanner {
                    setupProgressCard(vm: vm)
                }
                allPlatformsRow(vm: vm)
                Text("智能体平台")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, CalmNativeTheme.Space.sm)
                    .padding(.top, CalmNativeTheme.Space.xs)
                ForEach(vm.platforms) { row in
                    LineupPlatformRowView(
                        row: row,
                        onSelect: { bridge.send(.selectLineupPlatform(row.id)) },
                        onInspect: {
                            bridge.send(.openWindow(.settings))
                            bridge.send(.selectSettingsTab(.platforms))
                            bridge.send(.inspectSettingsPlatform(row.id))
                        }
                    )
                    .equatable()
                }
            }
            .padding(CalmNativeTheme.Space.md)
        }
        .background(CalmNativeTheme.Surface.card(colorScheme).opacity(0.55))
    }

    private func setupProgressCard(vm: LineupWallViewModel) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("平台接入进度")
                    .font(.system(size: 12, weight: .semibold))
                Spacer()
                Text("\(vm.connectedPlatformCount)/\(vm.totalPlatformCount)")
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            HStack(spacing: 8) {
                Button("接入引导") { bridge.send(.openWindow(.onboarding)) }
                    .controlSize(.small)
                Button("平台设置") {
                    bridge.send(.openWindow(.settings))
                    bridge.send(.selectSettingsTab(.platforms))
                }
                .controlSize(.small)
            }
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                .fill(CalmNativeTheme.Surface.card(colorScheme))
                .overlay(
                    RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                        .strokeBorder(Color.primary.opacity(CalmNativeTheme.Opacity.border), lineWidth: 1)
                )
        )
        .accessibilityIdentifier("sonori.lineup.setupProgress")
    }

    private func allPlatformsRow(vm: LineupWallViewModel) -> some View {
        let selected = vm.selectedPlatformId == nil
        return Button {
            bridge.send(.selectLineupPlatform(nil))
        } label: {
            HStack(spacing: 10) {
                Image(systemName: "square.grid.2x2.fill")
                    .font(.system(size: 14))
                    .frame(width: 28, height: 28)
                    .background(
                        RoundedRectangle(cornerRadius: 7, style: .continuous)
                            .fill(Color.primary.opacity(0.10))
                    )
                Text("全部")
                    .font(.system(size: 13, weight: selected ? .semibold : .regular))
                Spacer()
                Text("\(vm.allSpeakersCount)")
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .background(
                RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base)
                    .fill(Color.primary.opacity(selected ? CalmNativeTheme.Opacity.selected : 0))
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("sonori.lineup.platform.all")
    }

    private func speakerListColumn(vm: LineupWallViewModel) -> some View {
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
                            onPreview: { bridge.send(.previewAnnouncementSample) },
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

private struct LineupPlatformRowView: View, Equatable {
    let row: LineupPlatformRowSnapshot
    let onSelect: () -> Void
    let onInspect: () -> Void

    static func == (lhs: Self, rhs: Self) -> Bool { lhs.row == rhs.row }

    var body: some View {
        HStack(spacing: 10) {
            Button(action: onSelect) {
                HStack(spacing: 10) {
                    BrandTileView(spec: row.brandTile, size: 28)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(row.name)
                            .font(.system(size: 13, weight: row.isSelected ? .semibold : .medium))
                            .lineLimit(1)
                        HStack(spacing: 4) {
                            Circle()
                                .fill(row.enabled ? Color.green : Color.secondary.opacity(0.4))
                                .frame(width: 6, height: 6)
                            Text(row.linkLabel)
                                .font(.system(size: 11))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                    }
                    Spacer()
                    Text("\(row.speakerCount)")
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundStyle(.secondary)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Button(action: onInspect) {
                Image(systemName: "info.circle")
                    .font(.system(size: 12))
                    .foregroundStyle(.secondary)
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("sonori.lineup.platform.info.\(row.id)")
        }
        .padding(.horizontal, 8)
        .frame(height: CalmNativeTheme.Size.lineupSidebarRowHeight)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base)
                .fill(Color.primary.opacity(row.isSelected ? CalmNativeTheme.Opacity.selected : 0))
        )
        .accessibilityIdentifier("sonori.lineup.platform.\(row.id)")
    }
}

private struct LineupSpeakerCardRowView: View, Equatable {
    let card: LineupSpeakerCardSnapshot
    let colorScheme: ColorScheme
    let onSelect: () -> Void
    let onPreview: () -> Void
    let onToggleMute: (Bool) -> Void

    static func == (lhs: Self, rhs: Self) -> Bool {
        lhs.card == rhs.card && lhs.colorScheme == rhs.colorScheme
    }

    var body: some View {
        HStack(spacing: CalmNativeTheme.Space.md) {
            Button(action: onSelect) {
                HStack(spacing: 10) {
                    BrandTileView(spec: card.brandTile, size: 20)
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 6) {
                            SourceBadgeView(text: card.scopeBadge, isOverridden: card.overridesDefaults)
                            Text(card.displayName)
                                .font(.system(size: 13, weight: .semibold))
                                .lineLimit(1)
                            if card.isPinned {
                                Image(systemName: "pin.fill")
                                    .font(.system(size: 10))
                                    .foregroundStyle(.secondary)
                            }
                        }
                        if let excerpt = card.lastReportExcerpt {
                            Text(excerpt)
                                .font(.system(size: 11))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                    }
                    Spacer()
                    HStack(spacing: 6) {
                        BrandTileView(spec: card.providerTile, size: 16)
                        Text(card.voiceChipLabel)
                            .font(.system(size: 11))
                            .lineLimit(1)
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(
                        Capsule()
                            .strokeBorder(Color.primary.opacity(CalmNativeTheme.Opacity.border), lineWidth: 1)
                    )
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Button(action: onPreview) {
                Image(systemName: "play.circle")
                    .font(.system(size: 14))
            }
            .buttonStyle(.plain)
            .accessibilityLabel("试听 \(card.displayName)")
            .accessibilityIdentifier("sonori.lineup.preview.\(card.identity.sessionId)")

            LineupMuteSwitch(
                displayName: card.displayName,
                isMuted: card.isMuted,
                sessionId: card.identity.sessionId,
                onToggle: onToggleMute
            )
        }
        .padding(10)
        .opacity(card.isMuted ? CalmNativeTheme.Opacity.mutedRow : 1.0)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                .fill(CalmNativeTheme.Surface.card(colorScheme))
                .overlay(
                    RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                        .strokeBorder(
                            Color.primary.opacity(
                                card.isSelected ? CalmNativeTheme.Opacity.selected * 2.2 : CalmNativeTheme.Opacity.border
                            ),
                            lineWidth: card.isSelected ? 1.5 : 1
                        )
                )
        )
    }
}

private struct LineupMuteSwitch: View {
    let displayName: String
    let isMuted: Bool
    let sessionId: String
    let onToggle: (Bool) -> Void

    var body: some View {
        Button {
            onToggle(!isMuted)
        } label: {
            Capsule(style: .continuous)
                .fill(isMuted ? Color.accentColor : Color.primary.opacity(0.18))
                .frame(width: 28, height: 16)
                .overlay(alignment: isMuted ? .trailing : .leading) {
                    Circle()
                        .fill(Color.white)
                        .frame(width: 12, height: 12)
                        .padding(2)
                }
                .frame(minWidth: 28, minHeight: 28)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .focusEffectDisabled()
        .accessibilityLabel("静音 \(displayName)")
        .accessibilityValue(isMuted ? "已静音" : "未静音")
        .accessibilityIdentifier("sonori.lineup.mute.\(sessionId)")
    }
}

private struct LineupStatusHeadlineLabel: View {
    @ObservedObject var store: SurfaceStore<String>

    var body: some View {
        Text(store.value)
            .font(.system(size: 11))
            .foregroundStyle(.secondary)
    }
}
