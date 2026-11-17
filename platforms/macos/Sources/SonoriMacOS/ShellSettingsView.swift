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
    @Environment(\.colorScheme) private var colorScheme

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
    }

    public var body: some View {
        let surface = bridge.settingsStore.value
        let vm = surface.viewModel
        HStack(spacing: 0) {
            SettingsSidebarView(
                bridge: bridge,
                items: vm.sidebarItems,
                width: vm.sidebarWidth
            )
            Divider().opacity(CalmNativeTheme.Opacity.border)
            VStack(alignment: .leading, spacing: 0) {
                if let errorMessage = bridge.lastErrorStore.value {
                    BridgeErrorBanner(message: errorMessage) {
                        bridge.clearError()
                    }
                    Divider().opacity(CalmNativeTheme.Opacity.border)
                }
                ScrollView {
                    VStack(alignment: .leading, spacing: CalmNativeTheme.Space.lg) {
                        switch vm.activeTab {
                        case .general:
                            GeneralSettingsPane(bridge: bridge, general: vm.general)
                        case .platforms:
                            PlatformsSettingsPane(
                                bridge: bridge,
                                platforms: vm.platforms,
                                inspectedPlatform: vm.inspectedPlatform,
                                isVoiceDrawerOpen: surface.isVoiceDrawerOpen,
                                voiceDrawerTarget: surface.voiceDrawerTarget
                            )
                        case .voices:
                            VoicesSettingsPane(
                                bridge: bridge,
                                voices: vm.voices,
                                bulletinSettings: vm.announce.bulletin
                            )
                        case .personas:
                            PersonasSettingsPane(bridge: bridge, personas: vm.personas)
                        case .announce:
                            AnnounceSettingsPane(
                                bridge: bridge,
                                announce: vm.announce,
                                summaryProvider: vm.voices.summaryProvider
                            )
                        case .status:
                            StatusSettingsPane(
                                bridge: bridge,
                                status: vm.status,
                                filteredEvidence: vm.filteredEvidence
                            )
                        case .about:
                            AboutSettingsView(bridge: bridge)
                        }
                    }
                    .padding(CalmNativeTheme.Space.xl)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
        }
        .frame(minWidth: vm.windowSize.width, minHeight: vm.windowSize.height)
        .background(CalmNativeTheme.Surface.canvas(colorScheme))
    }
}

private struct SettingsSidebarView: View {
    let bridge: SonoriBridge
    let items: [SettingsSidebarItemSnapshot]
    let width: CGFloat

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(items, id: \.id) { item in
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
        .frame(width: width)
    }
}
