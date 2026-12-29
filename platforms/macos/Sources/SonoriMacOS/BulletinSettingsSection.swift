import AppKit

final class GeminiDecisionTriageBar: SurfaceStack {
    private let bridge: SonoriBridge
    private var editor: CredentialEditor?

    init(bridge: SonoriBridge) {
        self.bridge = bridge
        super.init(gap: 6)
    }

    private func setEditing(_ editing: Bool) {
        editor = editing ? CredentialEditor(
            bridge: bridge, provider: .gemini, title: "Gemini",
            errorID: "sonori.settings.announce.decisionKeyError", canDelete: false
        ) { [weak self] in self?.setEditing(false) } : nil
        render(bridge.settingsStore.value.settings.announce.bulletin)
    }

    func render(_ settings: BulletinSettingsSnapshot) {
        let ready = settings.geminiDecisionKeyConfigured
        let enable = toggle("云端智能预分诊（Gemini Decision API）", settings.decisionTriageEnabled,
                            "sonori.settings.announce.decisionTriage") { [weak self] enabled in
            self?.bridge.send(.setDecisionTriageEnabled(enabled))
            if enabled && !ready { self?.setEditing(true) }
        }
        let text = ready ? "Gemini 密钥已就绪（\(settings.geminiDecisionStatusText)）" : "未配置 Gemini API Key（复用 Gemini 密钥槽）"
        let status = label(text, color: ready ? .systemGreen : .secondaryLabelColor, lines: 0,
                           id: "sonori.settings.announce.decisionKeyStatus")
        let title = editor == nil ? (ready ? "更换密钥" : "配置密钥") : "收起密钥"
        var actions: [NSView] = [status, spring(), button(title, "sonori.settings.announce.decisionKey") { [weak self] in
            self?.setEditing(self?.editor == nil)
        }]
        if ready {
            actions.append(button("清除") { [weak self] in
                if self?.editor == nil { self?.setEditing(true) }
                self?.editor?.delete()
            })
        }
        var views: [NSView] = [divider(), enable, detail("开启且已配置 Gemini Key 时先以 1.5s 超时裁决切入角与脉络裁剪；超时或关闭时自动 0ms 本地判定"), row(actions)]
        if let editor { views.append(editor) }
        setContent(views)
    }
}

@MainActor
func bulletinSettings(_ settings: BulletinSettingsSnapshot, provider: SummaryProvider, bridge: SonoriBridge) -> [NSView] {
    let engine = choices("撰稿引擎", SummaryProvider.allCases, provider,
                         "sonori.settings.announce.summaryProvider", titleFor: \.title) { bridge.send(.selectSummaryProvider($0)) }
    let mode = segments("播报模式", BroadcastMode.allCases, settings.mode,
                        "sonori.settings.announce.broadcastMode", titleFor: \.title) { bridge.send(.setBroadcastMode($0)) }
    let surface = segments("展现位置", BulletinSurface.allCases, settings.surface,
                           "sonori.settings.announce.bulletinSurface", titleFor: \.title) { bridge.send(.setBulletinSurface($0)) }
    var views: [NSView] = [divider(), heading("静音简报与屏幕便签", 15), engine,
                           row([label("播报模式"), mode]), row([label("展现位置"), surface])]
    if settings.surface == .cornerStack {
        let corners = ScreenCorner.allCases.map { corner in
            chip(corner.title, nil, selected: settings.anchor == .preset(corner: corner)) {
                bridge.send(.setBulletinAnchor(.preset(corner: corner)))
            }
        }
        views.append(row([label("停靠角落"), row(corners, equal: true)]))
    }
    let capacity = segments("同屏便签上限", BulletinCapacity.allCases, settings.capacity,
                            "sonori.settings.announce.bulletinCapacity", titleFor: \.title) { bridge.send(.setBulletinCapacity($0)) }
    views.append(row([label("同屏便签上限"), capacity]))
    views.append(row([label("播报风格：\(settings.currentStyleTitle)"), spring(),
                      button("前往播报风格设置…", "sonori.settings.announce.openStyleSettings") { bridge.send(.selectSettingsTab(.personas)) }]))
    return views
}
