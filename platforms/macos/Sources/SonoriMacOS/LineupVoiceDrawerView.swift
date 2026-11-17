import SwiftUI

public struct LineupVoiceDrawerViewModel: Equatable, Sendable {
    public let width: CGFloat = CalmNativeTheme.Size.voiceDrawerWidth
    public let isOpen: Bool
    public let targetSpeaker: SpeakerIdentity
    public let targetBrandTile: BrandTileSpec
    public let speakerTitle: String
    public let scopeCaption: String
    public let activeTab: DrawerTabId
    public let tabs: [DrawerTabId]
    public let expandedComboField: DrawerComboField?
    public let comboRows: [ComboRowSnapshot]
    public let voicePicker: VoicePickerSnapshot
    public let styleGroups: [StyleGroupSnapshot]
    public let deliveryCue: String
    public let readingShape: SummaryForm
    public let rateMultiplier: Double
    public let rateMultiplierText: String
    public let volumePercent: Double
    public let volumePercentText: String
    public let isMuted: Bool
    public let sample: ComboSampleSnapshot
    public var isDeepSeekVoice: Bool { voicePicker.currentVoiceId.hasPrefix("deepseek:") }

    public init(snapshot: VoiceDrawerSnapshot) {
        let spk = snapshot.targetSpeaker ?? .platformSpeaker("codex")
        self.isOpen = snapshot.isOpen
        self.targetSpeaker = spk
        self.targetBrandTile = snapshot.targetBrandTile
        self.speakerTitle = snapshot.speakerTitle
        self.scopeCaption = snapshot.scopeCaption
        self.activeTab = snapshot.activeTab
        self.tabs = snapshot.tabs
        self.expandedComboField = snapshot.expandedComboField
        self.comboRows = snapshot.comboRows
        self.voicePicker = snapshot.voicePicker
        self.styleGroups = snapshot.styleGroups
        self.deliveryCue = snapshot.deliveryCue
        self.readingShape = snapshot.readingShape
        let rate = Double(snapshot.rateMilli) / 1000.0
        self.rateMultiplier = rate
        self.rateMultiplierText = String(format: "%.2f×", rate)
        let vol = Double(snapshot.volumeMilli) / 10.0
        self.volumePercent = vol
        self.volumePercentText = "\(snapshot.volumeMilli / 10)%"
        self.isMuted = snapshot.isMuted
        self.sample = snapshot.sample
    }
}

public struct LineupVoiceDrawerView: View {
    public let bridge: SonoriBridge
    public let isEmbedded: Bool
    @Environment(\.colorScheme) private var colorScheme

    public init(bridge: SonoriBridge, isEmbedded: Bool = false) {
        self.bridge = bridge
        self.isEmbedded = isEmbedded
    }

    public var body: some View {
        let surface = bridge.voiceDrawerStore.value
        let vm = surface.viewModel
        VStack(alignment: .leading, spacing: 0) {
            VoiceDrawerHeaderView(bridge: bridge, vm: vm)
            Divider().opacity(CalmNativeTheme.Opacity.border)
            if isEmbedded {
                drawerTabBody(vm: vm, recentDeliveries: surface.recentDeliveries)
            } else {
                ScrollView {
                    drawerTabBody(vm: vm, recentDeliveries: surface.recentDeliveries)
                }
            }
        }
        .frame(width: isEmbedded ? nil : vm.width)
        .frame(maxWidth: isEmbedded ? .infinity : nil)
        .background(CalmNativeTheme.Surface.canvas(colorScheme))
    }

    @ViewBuilder
    private func drawerTabBody(
        vm: LineupVoiceDrawerViewModel,
        recentDeliveries: [RecentDeliverySnapshot]
    ) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            switch vm.activeTab {
            case .voice:
                VoiceDrawerVoiceTab(bridge: bridge, vm: vm)
            case .announce:
                VoiceDrawerAnnounceTab(bridge: bridge, vm: vm)
            case .sessions:
                VoiceDrawerSessionsTab(items: recentDeliveries)
            case .advanced:
                VoiceDrawerAdvancedTab(bridge: bridge, vm: vm)
            }
        }
        .padding(CalmNativeTheme.Space.md)
    }
}

private struct VoiceDrawerHeaderView: View {
    let bridge: SonoriBridge
    let vm: LineupVoiceDrawerViewModel

    var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
            HStack(spacing: 8) {
                BrandTileView(spec: vm.targetBrandTile, size: 20)
                Text(vm.speakerTitle)
                    .font(.system(size: 13, weight: .semibold))
                    .lineLimit(1)
                Spacer()
                Button("完成") {
                    bridge.send(.closeVoiceDrawer)
                }
                .controlSize(.small)
                .accessibilityIdentifier("sonori.drawer.close")
            }
            Text(vm.scopeCaption)
                .font(.system(size: 11))
                .foregroundStyle(.secondary)
            Picker(
                "分段",
                selection: Binding(get: { vm.activeTab }, set: { bridge.send(.selectDrawerTab($0)) })
            ) {
                ForEach(vm.tabs, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .accessibilityIdentifier("tabs")
        }
        .padding(CalmNativeTheme.Space.md)
    }
}
