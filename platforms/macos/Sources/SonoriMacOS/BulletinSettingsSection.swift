import AppKit

final class GeminiDecisionTriageBar: SurfaceStack {
    private let bridge: SonoriBridge
    private var editor: CredentialEditor?
    private let status = label("", lines: 0, id: "sonori.settings.announce.decisionKeyStatus")
    private lazy var enable = toggle("云端智能预分诊（Gemini Decision API）", false,
                                     "sonori.settings.announce.decisionTriage") { [weak self] enabled in
        guard let self else { return }
        bridge.send(.setDecisionTriageEnabled(enabled))
        if enabled && !bridge.snapshot.settings.announce.bulletin.geminiDecisionKeyConfigured {
            setEditing(true)
        }
    }
    private lazy var configure = button("", "sonori.settings.announce.decisionKey") { [weak self] in
        self?.setEditing(self?.editor == nil)
    }
    private lazy var clear = button("清除") { [weak self] in
        if self?.editor == nil { self?.setEditing(true) }
        self?.editor?.delete()
    }
    private lazy var controls: [NSView] = [
        divider(), enable, detail("开启且已配置 Gemini Key 时先以 1.5s 超时裁决切入角与脉络裁剪；超时或关闭时自动 0ms 本地判定"),
        row([status, spring(), configure, clear])
    ]

    init(bridge: SonoriBridge) {
        self.bridge = bridge
        super.init(gap: 6)
        setContent(controls)
    }

    private func setEditing(_ editing: Bool) {
        editor = editing ? CredentialEditor(
            bridge: bridge, provider: .gemini, title: "Gemini",
            errorID: "sonori.settings.announce.decisionKeyError", canDelete: false
        ) { [weak self] in self?.setEditing(false) } : nil
        setContent(controls + [editor].compactMap { $0 })
        render(bridge.settingsStore.value.settings.announce.bulletin)
    }

    func render(_ settings: BulletinSettingsSnapshot) {
        let ready = settings.geminiDecisionKeyConfigured
        enable.state = settings.decisionTriageEnabled ? .on : .off
        status.stringValue = ready ? "Gemini 密钥已就绪（\(settings.geminiDecisionStatusText)）" : "未配置 Gemini API Key（复用 Gemini 密钥槽）"
        status.textColor = ready ? .systemGreen : .secondaryLabelColor
        configure.title = editor == nil ? (ready ? "更换密钥" : "配置密钥") : "收起密钥"
        clear.isHidden = !ready
    }
}

final class BulletinSettingsSection: SurfaceStack {
    private let engine: NSPopUpButton
    private let mode: NSSegmentedControl
    private let surface: NSSegmentedControl
    private let capacity: NSSegmentedControl
    private let corners: [ChipControl]
    private let cornerRow: SurfaceStack
    private let style = label("")

    init(bridge: SonoriBridge) {
        let settings = bridge.settingsStore.value.settings
        let current = settings.announce.bulletin
        engine = choiceMenu("撰稿引擎", SummaryProvider.allCases, settings.voices.summaryProvider,
                            "sonori.settings.announce.summaryProvider", titleFor: \.title) { bridge.send(.selectSummaryProvider($0)) }
        mode = segments("播报模式", BroadcastMode.allCases, current.mode,
                        "sonori.settings.announce.broadcastMode", titleFor: \.title) { bridge.send(.setBroadcastMode($0)) }
        surface = segments("展现位置", BulletinSurface.allCases, current.surface,
                           "sonori.settings.announce.bulletinSurface", titleFor: \.title) { bridge.send(.setBulletinSurface($0)) }
        corners = ScreenCorner.allCases.map { corner in
            ChipControl(corner.title, nil, selected: current.anchor == .preset(corner: corner)) {
                bridge.send(.setBulletinAnchor(.preset(corner: corner)))
            }
        }
        cornerRow = row([label("停靠角落"), row(corners.map(\.button), equal: true)])
        capacity = segments("同屏便签上限", BulletinCapacity.allCases, current.capacity,
                            "sonori.settings.announce.bulletinCapacity", titleFor: \.title) { bridge.send(.setBulletinCapacity($0)) }
        let openStyle = button("前往播报风格设置…", "sonori.settings.announce.openStyleSettings") {
            bridge.send(.selectSettingsTab(.personas))
        }
        super.init(gap: 10)
        setContent([divider(), heading("静音简报与屏幕便签", 15), row([label("撰稿引擎"), engine]),
                    row([label("播报模式"), mode]), row([label("展现位置"), surface]), cornerRow,
                    row([label("同屏便签上限"), capacity]), row([style, spring(), openStyle])])
    }

    func render(_ settings: BulletinSettingsSnapshot, provider: SummaryProvider) {
        engine.selectItem(at: SummaryProvider.allCases.firstIndex(of: provider) ?? -1)
        mode.selectedSegment = BroadcastMode.allCases.firstIndex(of: settings.mode) ?? -1
        surface.selectedSegment = BulletinSurface.allCases.firstIndex(of: settings.surface) ?? -1
        capacity.selectedSegment = BulletinCapacity.allCases.firstIndex(of: settings.capacity) ?? -1
        cornerRow.isHidden = settings.surface != .cornerStack
        for (corner, control) in zip(ScreenCorner.allCases, corners) {
            control.update(selected: settings.anchor == .preset(corner: corner))
        }
        style.stringValue = "播报风格：\(settings.currentStyleTitle)"
    }
}
