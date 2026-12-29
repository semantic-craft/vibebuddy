import AppKit

final class AnnounceSettingsPane: SurfaceStack {
    private let finish: ActionButton
    private let quiet: ActionButton
    private let prefix: AnnouncePrefixControls
    private let bulletin: BulletinSettingsSection
    private let triage: GeminiDecisionTriageBar

    init(bridge: SonoriBridge) {
        let current = bridge.settingsStore.value.settings.announce
        finish = toggle("会话结束或需确认时播报", current.announcesTurnFinish, "sonori.settings.announce.turnFinish") {
            bridge.send(.setAnnouncesTurnFinish($0))
        }
        quiet = toggle("", current.quietHoursEnabled, "sonori.settings.quietHours") { enabled in
            let settings = bridge.snapshot.settings.announce
            bridge.send(.setQuietHours(enabled: enabled, startHour: settings.quietHoursStart, endHour: settings.quietHoursEnd))
        }
        prefix = AnnouncePrefixControls(bridge: bridge, prefixMode: current.prefixMode, customPrefix: current.customPrefix)
        bulletin = BulletinSettingsSection(bridge: bridge)
        triage = GeminiDecisionTriageBar(bridge: bridge)
        super.init(gap: 10)
        setContent([heading("播报规则与时段"),
                    detail("与 Antigravity 原生体验一致：所有智能体均不播放回合开始音，仅在会话结束或等待你确认时播报项目名与简洁摘要。"),
                    finish, quiet, prefix, bulletin, triage])
    }

    func render(_ settings: AnnounceSettingsSnapshot, provider: SummaryProvider) {
        finish.state = settings.announcesTurnFinish ? .on : .off
        quiet.title = "启用免打扰时段（\(settings.quietHoursStart):00 - \(settings.quietHoursEnd):00）"
        quiet.state = settings.quietHoursEnabled ? .on : .off
        prefix.sync(settings.prefixMode, settings.customPrefix)
        bulletin.render(settings.bulletin, provider: provider)
        triage.render(settings.bulletin)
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
