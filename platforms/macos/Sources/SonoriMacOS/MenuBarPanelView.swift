import AppKit
import SwiftUI

public struct MenuBarPanelView: View {
    public let bridge: SonoriBridge
    public let surface: MenuBarPanelSurfaceState
    public var onCopyExcerpt: (String) -> Void
    public var onQuit: () -> Void
    public var onOpenShellWindow: ((ShellWindowId) -> Void)?
    public var onNavigate: ((ShellWindowId, HostIntent) -> Void)?
    @Environment(\.colorScheme) private var colorScheme

    public init(
        bridge: SonoriBridge,
        surface: MenuBarPanelSurfaceState? = nil,
        onCopyExcerpt: @escaping (String) -> Void = { _ in },
        onQuit: @escaping () -> Void = {},
        onOpenShellWindow: ((ShellWindowId) -> Void)? = nil,
        onNavigate: ((ShellWindowId, HostIntent) -> Void)? = nil
    ) {
        self.bridge = bridge
        self.surface = surface ?? bridge.menuBarPanelStore.value
        self.onCopyExcerpt = onCopyExcerpt
        self.onQuit = onQuit
        self.onOpenShellWindow = onOpenShellWindow
        self.onNavigate = onNavigate
    }

    public var body: some View {
        let vm = MenuBarPanelViewModel(surface: surface)
        VStack(alignment: .leading, spacing: 10) {
            MenuBarStatusHeaderView(vm: vm, bellState: surface.menuBar.bellState)
            if let pill = surface.menuBar.updatePill {
                MenuBarUpdatePillRow(pill: pill) {
                    navigateTo(.settings, intent: .openSettingsTo(tab: .about, platformId: nil))
                }
            }
            MenuBarBroadcastModeBar(bridge: bridge, activeMode: surface.menuBar.broadcastMode)
            MenuBarNowPlayingCard(bridge: bridge, vm: vm, nowPlaying: surface.nowPlaying)
            MenuBarGlobalPersonaSection(
                bridge: bridge,
                chips: surface.menuBar.personaChips ?? [],
                onManagePersonas: {
                    navigateTo(.settings, intent: .openSettingsTo(tab: .personas, platformId: nil))
                }
            )
            MenuBarRecentDeliveriesSection(
                bridge: bridge,
                vm: vm,
                onCopyExcerpt: onCopyExcerpt,
                onOpenLineupSpeaker: { platformId, speaker in
                    navigateTo(.lineup, intent: .openLineupTo(platformId: platformId))
                    bridge.send(.selectLineupSpeaker(speaker))
                }
            )
            Divider().opacity(0.4)
            MenuBarBottomActionsSection(
                bridge: bridge,
                vm: vm,
                onOpenShellWindow: openShellWindow,
                onQuit: onQuit
            )
        }
        .padding(MenuBarPanel.panelPadding)
        .frame(width: MenuBarPanel.panelWidth)
        .background(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(CalmNativeTheme.Surface.canvas(colorScheme))
                .overlay(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .strokeBorder(Color.primary.opacity(0.12), lineWidth: 1)
                )
        )
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    private func openShellWindow(_ kind: ShellWindowId) {
        if let onOpenShellWindow {
            onOpenShellWindow(kind)
        } else {
            bridge.send(.openWindow(kind))
        }
    }

    private func navigateTo(_ kind: ShellWindowId, intent: HostIntent) {
        if let onNavigate {
            onNavigate(kind, intent)
        } else {
            bridge.send(intent)
        }
    }
}
