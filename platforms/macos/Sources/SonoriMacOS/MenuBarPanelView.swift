import AppKit
import SwiftUI

public struct MenuBarPanelView: View {
    public let bridge: SonoriBridge
    public var snapshot: WorkbenchSnapshot?
    public var onCopyExcerpt: (String) -> Void
    public var onQuit: () -> Void
    public var onOpenShellWindow: ((ShellWindowId) -> Void)?

    public init(
        bridge: SonoriBridge,
        snapshot: WorkbenchSnapshot? = nil,
        onCopyExcerpt: @escaping (String) -> Void = { _ in },
        onQuit: @escaping () -> Void = {},
        onOpenShellWindow: ((ShellWindowId) -> Void)? = nil
    ) {
        self.bridge = bridge
        self.snapshot = snapshot
        self.onCopyExcerpt = onCopyExcerpt
        self.onQuit = onQuit
        self.onOpenShellWindow = onOpenShellWindow
    }

    public var body: some View {
        if let snapshot {
            MenuBarPanelContentView(
                bridge: bridge,
                surface: MenuBarPanelSurfaceState(snapshot: snapshot),
                onCopyExcerpt: onCopyExcerpt,
                onQuit: onQuit,
                onOpenShellWindow: onOpenShellWindow
            )
        } else {
            LiveMenuBarPanelContentView(
                bridge: bridge,
                store: bridge.menuBarPanelStore,
                onCopyExcerpt: onCopyExcerpt,
                onQuit: onQuit,
                onOpenShellWindow: onOpenShellWindow
            )
        }
    }
}

private struct LiveMenuBarPanelContentView: View {
    let bridge: SonoriBridge
    @ObservedObject var store: SurfaceStore<MenuBarPanelSurfaceState>
    let onCopyExcerpt: (String) -> Void
    let onQuit: () -> Void
    let onOpenShellWindow: ((ShellWindowId) -> Void)?

    var body: some View {
        MenuBarPanelContentView(
            bridge: bridge,
            surface: store.value,
            onCopyExcerpt: onCopyExcerpt,
            onQuit: onQuit,
            onOpenShellWindow: onOpenShellWindow
        )
    }
}

private struct MenuBarPanelContentView: View {
    let bridge: SonoriBridge
    let surface: MenuBarPanelSurfaceState
    let onCopyExcerpt: (String) -> Void
    let onQuit: () -> Void
    let onOpenShellWindow: ((ShellWindowId) -> Void)?
    @Environment(\.colorScheme) private var colorScheme

    private var canvasColor: Color {
        CalmNativeTheme.Surface.canvas(colorScheme)
    }

    private var cardColor: Color {
        CalmNativeTheme.Surface.card(colorScheme)
    }

    var body: some View {
        let vm = MenuBarPanelViewModel(surface: surface)
        VStack(alignment: .leading, spacing: 10) {
            statusHeader(vm: vm, menuBar: surface.menuBar)
            if let pill = surface.menuBar.updatePill {
                updatePillRow(pill: pill)
            }
            broadcastModeBar(menuBar: surface.menuBar)
            nowPlayingCard(vm: vm, np: surface.nowPlaying)
            globalPersonaSection(menuBar: surface.menuBar)
            recentDeliveriesSection(vm: vm)
            Divider().opacity(0.4)
            bottomActionsSection(vm: vm)
        }
        .padding(MenuBarPanel.panelPadding)
        .frame(width: MenuBarPanel.panelWidth)
        .background(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(canvasColor)
                .overlay(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .strokeBorder(Color.primary.opacity(0.12), lineWidth: 1)
                )
        )
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    private func statusHeader(vm: MenuBarPanelViewModel, menuBar: MenuBarSnapshot) -> some View {
        HStack(spacing: 6) {
            Circle()
                .fill(phaseDotColor(for: menuBar.bellState))
                .frame(width: 7, height: 7)
            Text(vm.statusHeadline)
                .font(.system(size: 12, weight: .semibold))
                .accessibilityIdentifier(vm.phaseIdentifier)
            Spacer()
            Text(vm.pendingBadgeText)
                .font(.system(size: 11).monospacedDigit())
                .foregroundStyle(.secondary)
                .accessibilityIdentifier(vm.pendingIdentifier)
        }
    }

    private func broadcastModeBar(menuBar: MenuBarSnapshot) -> some View {
        HStack(spacing: 6) {
            ForEach(BroadcastMode.allCases, id: \.self) { mode in
                let selected = menuBar.broadcastMode == mode
                Button(mode.title) { bridge.send(.setBroadcastMode(mode)) }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .font(.system(size: 11, weight: selected ? .semibold : .regular))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .frame(maxWidth: .infinity)
                    .background(
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .fill(Color.primary.opacity(selected ? 0.15 : 0.05))
                    )
                    .accessibilityIdentifier("sonori.menu.mode.\(mode.rawValue)")
            }
        }
    }

    private func nowPlayingCard(vm: MenuBarPanelViewModel, np: NowPlayingSnapshot) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(np.speakerTitle).font(.system(size: 12, weight: .semibold)).lineLimit(1)
                Spacer()
                Text(np.voiceSummary).font(.system(size: 11)).foregroundStyle(.secondary).lineLimit(1)
            }
            Text(np.bodyText).font(.system(size: 12)).foregroundStyle(.primary.opacity(0.88)).lineLimit(3).frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 6) {
                Button(vm.pauseButtonTitle) { bridge.send(.togglePause) }
                    .disabled(!np.canPauseOrResume).frame(maxWidth: .infinity).accessibilityIdentifier(vm.pauseIdentifier)
                Button("跳过") { bridge.send(.skipPlayback) }
                    .disabled(!np.canSkip).frame(maxWidth: .infinity).accessibilityIdentifier(vm.skipIdentifier)
                Button(vm.isQuietActive ? "关闭勿扰" : "勿扰") { bridge.send(.toggleQuiet(!vm.isQuietActive)) }
                    .frame(maxWidth: .infinity).accessibilityIdentifier(vm.quietIdentifier)
            }
            .controlSize(.small)
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: 8).fill(cardColor).overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Color.primary.opacity(0.12), lineWidth: 1))
        )
    }

    private func globalPersonaSection(menuBar: MenuBarSnapshot) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("播报风格")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(.secondary)
                Spacer()
                Button("管理…") {
                    openShellWindow(.settings)
                    bridge.send(.selectSettingsPanel(.personas))
                }
                .buttonStyle(.plain)
                .focusEffectDisabled()
                .font(.system(size: 11))
                .foregroundStyle(.secondary)
                .accessibilityIdentifier("sonori.persona.settings")
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(menuBar.personaChips) { chip in
                        Button(chip.title) {
                            let target: String? = chip.id == "standard" ? nil : chip.id
                            bridge.send(.setGlobalPersona(target))
                        }
                        .buttonStyle(.plain)
                        .focusEffectDisabled()
                        .font(.system(size: 11, weight: chip.isSelected ? .semibold : .regular))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(
                            Capsule()
                                .fill(Color.primary.opacity(chip.isSelected ? 0.15 : 0.06))
                        )
                        .overlay(Capsule().strokeBorder(Color.primary.opacity(chip.isSelected ? 0.35 : 0.0), lineWidth: 1))
                        .accessibilityValue(chip.isSelected ? "已选中" : "未选中")
                        .accessibilityAddTraits(chip.isSelected ? .isSelected : [])
                        .accessibilityIdentifier(chip.axId)
                    }
                }
            }
        }
    }

    private func recentDeliveriesSection(vm: MenuBarPanelViewModel) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("最近播报")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(.secondary)
            if vm.showsEmptyState {
                Text("尚未收到智能体回报")
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.vertical, 6)
            } else {
                ForEach(vm.visibleDeliveries) { item in
                    Button {
                        bridge.send(.retryReport(item.reportId))
                    } label: {
                        HStack(alignment: .top, spacing: 8) {
                            Circle()
                                .fill(Color.primary.opacity(0.25))
                                .frame(width: 6, height: 6)
                                .padding(.top, 5)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.speakerLabel)
                                    .font(.system(size: 11, weight: .medium))
                                    .lineLimit(1)
                                Text(item.bodyExcerpt)
                                    .font(.system(size: 11))
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                            Spacer()
                        }
                        .padding(.vertical, 3)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .contextMenu {
                        Button("复制原文") { onCopyExcerpt(item.bodyExcerpt) }
                        Button("在阵容里调整…") {
                            openShellWindow(.lineup)
                            bridge.send(.selectLineupSpeaker(item.speaker))
                        }
                        Button("平台默认…") {
                            openShellWindow(.lineup)
                            bridge.send(.selectLineupSpeaker(.platformSpeaker(item.platformId)))
                        }
                    }
                }
            }
        }
    }

    private func bottomActionsSection(vm: MenuBarPanelViewModel) -> some View {
        VStack(spacing: 6) {
            HStack(spacing: 6) {
                Button("阵容 ⌘L") { openShellWindow(.lineup) }
                    .frame(maxWidth: .infinity)
                    .accessibilityIdentifier(vm.lineupButtonIdentifier)
                Button("设置 ⌘,") { openShellWindow(.settings) }
                    .frame(maxWidth: .infinity)
                    .accessibilityIdentifier(vm.settingsButtonIdentifier)
            }
            .controlSize(.small)
            HStack {
                Button(vm.isQuietActive ? "✓ 勿扰 ⇧⌘D" : "勿扰 ⇧⌘D") {
                    bridge.send(.toggleQuiet(!vm.isQuietActive))
                }
                .buttonStyle(.plain)
                .focusEffectDisabled()
                .font(.system(size: 11))
                Spacer()
                Button("退出 ⌘Q") { onQuit() }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .font(.system(size: 11))
                    .accessibilityIdentifier(vm.quitButtonIdentifier)
            }
        }
    }

    private func openShellWindow(_ kind: ShellWindowId) {
        if let onOpenShellWindow {
            onOpenShellWindow(kind)
        } else {
            bridge.send(.openWindow(kind))
        }
    }

    @ViewBuilder
    private func updatePillRow(pill: MenuBarUpdatePillSnapshot) -> some View {
        Button {
            bridge.send(.selectSettingsPanel(.about))
            bridge.send(.selectSettingsTab(.about))
            openShellWindow(.settings)
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "arrow.down.circle.fill")
                    .font(.system(size: 11))
                    .foregroundStyle(pill.isReadyToInstall ? .green : .accentColor)
                    .accessibilityHidden(true)
                Text(pill.title)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(.primary)
                Spacer()
                Text(pill.actionLabel)
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(pill.isReadyToInstall ? .green : .secondary)
                Image(systemName: "chevron.right")
                    .font(.system(size: 9))
                    .foregroundStyle(.secondary)
                    .accessibilityHidden(true)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .background(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .fill(Color.primary.opacity(0.06))
            )
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier(pill.axId)
        .accessibilityLabel(pill.title)
        .accessibilityValue(pill.actionLabel)
    }

    private func phaseDotColor(for state: SuzuBellState) -> Color {
        switch state {
        case .quiet: return .secondary
        case .speaking: return .green
        case .pending: return .orange
        case .paused: return .yellow
        case .doNotDisturb: return .purple
        case .silentBulletin: return .teal
        }
    }
}
