import AppKit

final class AnnounceSettingsPane: SurfaceStack {
    private let bridge: SonoriBridge
    private let triage: GeminiDecisionTriageBar
    private let prefix: AnnouncePrefixControls

    init(bridge: SonoriBridge) {
        self.bridge = bridge
        let current = bridge.settingsStore.value.settings.announce
        triage = GeminiDecisionTriageBar(bridge: bridge)
        prefix = AnnouncePrefixControls(bridge: bridge, prefixMode: current.prefixMode, customPrefix: current.customPrefix)
        super.init(gap: 10)
    }

    func render(_ settings: AnnounceSettingsSnapshot, provider: SummaryProvider) {
        let bridge = self.bridge
        let finish = toggle("会话结束或需确认时播报", settings.announcesTurnFinish, "sonori.settings.announce.turnFinish") {
            bridge.send(.setAnnouncesTurnFinish($0))
        }
        let start = settings.quietHoursStart
        let end = settings.quietHoursEnd
        let quiet = toggle("启用免打扰时段（\(start):00 - \(end):00）", settings.quietHoursEnabled, "sonori.settings.quietHours") {
            bridge.send(.setQuietHours(enabled: $0, startHour: start, endHour: end))
        }
        prefix.sync(settings.prefixMode, settings.customPrefix)
        triage.render(settings.bulletin)
        let views: [NSView] = [heading("播报规则与时段"),
                               detail("与 Antigravity 原生体验一致：所有智能体均不播放回合开始音，仅在会话结束或等待你确认时播报项目名与简洁摘要。"),
                               finish, quiet, prefix]
        setContent(views + bulletinSettings(settings.bulletin, provider: provider, bridge: bridge) + [triage])
    }
}

enum StatusSettingsPane {
    static func hookPortText(_ port: UInt16) -> String { "监听端口 127.0.0.1:\(String(port))" }

    @MainActor
    static func content(_ vm: ShellSettingsViewModel, bridge: SonoriBridge) -> [NSView] {
        let status = vm.status
        let port = status.boundHookPort.map(hookPortText) ?? "本地监听未绑定"
        var views: [NSView] = [
            heading("系统状态与诊断"),
            label("收件箱保留 \(status.retainedReportsCount) 条    会话上限 \(status.maxSessionsLimit)    单会话上限 \(status.maxReportsPerSession)    \(port)", lines: 0)
        ]
        if let error = status.lastError, !error.isEmpty {
            let message = label(error, color: .systemRed, lines: 0, id: "sonori.settings.status.lastError")
            message.isSelectable = true
            views.append(card([row([symbol("exclamationmark.triangle.fill", color: .systemRed), message])]))
        }
        views.append(segments("筛选", StatusFilterId.allCases, status.activeFilter, nil,
                              titleFor: \.title) { bridge.send(.selectStatusFilter($0)) })
        for item in vm.filteredEvidence {
            views.append(card([row([heading(item.platformName, 13), spring(), detail(item.healthStatus),
                                    detail("已收 \(item.receivedReports) 条")])]))
        }
        return views
    }
}
