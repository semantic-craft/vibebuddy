import AppKit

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

public final class LineupVoiceDrawerView: SurfaceStack {
    public let bridge: SonoriBridge
    public let isEmbedded: Bool
    private let header = SurfaceStack(inset: 12)
    private let body = SurfaceStack(gap: 12, inset: 12)
    private var previous: LineupVoiceDrawerViewModel?
    private var voice: VoiceDrawerVoiceTab?

    public init(bridge: SonoriBridge, isEmbedded: Bool = false) {
        self.bridge = bridge
        self.isEmbedded = isEmbedded
        super.init(gap: 0, fill: CalmNativeTheme.Surface.canvas)
        setContent([header, divider(), isEmbedded ? body : scrolling(body)])
        observe(bridge.voiceDrawerStore) { [weak self] in self?.render($0) }
    }

    private func render(_ surface: VoiceDrawerSurfaceState) {
        let vm = surface.viewModel
        let bridge = self.bridge
        let speaker = vm.targetSpeaker
        let changedPage = previous?.activeTab != vm.activeTab || previous?.targetSpeaker != speaker
        if changedPage || previous?.scopeCaption != vm.scopeCaption || previous?.speakerTitle != vm.speakerTitle {
            header.setContent([
                row([BrandTileView(spec: vm.targetBrandTile), heading(vm.speakerTitle, 13), spring(),
                     button("完成", "sonori.drawer.close") { bridge.send(.closeVoiceDrawer) }]),
                detail(vm.scopeCaption),
                segments("分段", vm.tabs, vm.activeTab, "tabs", titleFor: \.title) { bridge.send(.selectDrawerTab($0)) }
            ])
        }
        if previous?.targetSpeaker != speaker || vm.activeTab != .voice { voice = nil }
        previous = vm
        switch vm.activeTab {
        case .voice:
            let tab = voice ?? VoiceDrawerVoiceTab(bridge: bridge)
            voice = tab
            tab.render(vm)
            body.setContent([tab])
        case .announce:
            body.setContent([
                toggle("静音当前说话者", vm.isMuted) { bridge.send(.setSpeakerMuted(speaker: speaker, muted: $0)) },
                detail("所有智能体仅在会话完成或等待你确认时播报，附带项目名并按所选播报风格呈现摘要。")
            ])
        case .sessions:
            body.setContent(surface.recentDeliveries.isEmpty ? [detail("暂无该平台会话播报记录")] :
                surface.recentDeliveries.map { card([heading($0.speakerLabel, 13), detail($0.bodyExcerpt)]) })
        case .advanced:
            body.setContent([
                label("来源标识：\(speaker.source)", lines: 0),
                label("会话标识：\(speaker.sessionId)", lines: 0),
                row([button("恢复平台默认配置", "inheritance") { bridge.send(.followPlatformVoice(speaker)) }, spring()])
            ])
        }
        if changedPage && !isEmbedded { body.scrollPageToTop() }
    }
}
