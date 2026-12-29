import AppKit

extension MenuBarPanelView {
    func menuHeader(_ vm: MenuBarPanelViewModel, state: SuzuBellState) -> NSView {
        let color: NSColor = switch state {
        case .quiet: .secondaryLabelColor
        case .speaking: .systemGreen
        case .pending: .systemOrange
        case .paused: .systemYellow
        case .doNotDisturb: .systemPurple
        case .silentBulletin: .systemTeal
        }
        return row([symbol("circle.fill", color: color, size: 7),
                    label(vm.statusHeadline, 13, .semibold, id: vm.phaseIdentifier), spring(),
                    label(vm.pendingBadgeText, 11, color: .secondaryLabelColor, id: vm.pendingIdentifier)], gap: 6)
    }

    func nowPlaying(_ vm: MenuBarPanelViewModel, snapshot: NowPlayingSnapshot, bridge: SonoriBridge) -> NSView {
        let controls = row([
            button(vm.pauseButtonTitle, vm.pauseIdentifier, enabled: snapshot.canPauseOrResume) { bridge.send(.togglePause) },
            button("跳过", vm.skipIdentifier, enabled: snapshot.canSkip) { bridge.send(.skipPlayback) },
            button(vm.isQuietActive ? "关闭勿扰" : "勿扰", vm.quietIdentifier) { bridge.send(.toggleQuiet(!vm.isQuietActive)) }
        ], gap: 6, equal: true)
        return card([row([heading(snapshot.speakerTitle, 13), spring(), label(snapshot.voiceSummary, 12, color: .secondaryLabelColor)]),
                     label(snapshot.bodyText, lines: 3), controls])
    }

    func deliveries(_ vm: MenuBarPanelViewModel, bridge: SonoriBridge, copy: @escaping (String) -> Void,
                    adjust: @escaping (String, SpeakerIdentity) -> Void) -> NSView {
        var views: [NSView] = [heading("最近播报", 13)]
        if vm.showsEmptyState { views.append(detail("尚未收到智能体回报")) }
        for item in vm.visibleDeliveries {
            let info = column([label(item.speakerLabel, 12, .medium), detail(item.bodyExcerpt, lines: 1)], gap: 2)
            let content = row([symbol("circle.fill", color: .tertiaryLabelColor, size: 6), info])
            let retry = rowButton(content, "\(item.speakerLabel)，\(item.bodyExcerpt)") {
                bridge.send(.retryReport(item.reportId))
            }
            let menu = NSMenu()
            menu.addItem(DeliveryAction("复制原文") { copy(item.bodyExcerpt) })
            menu.addItem(DeliveryAction("在阵容里调整…") { adjust(item.platformId, item.speaker) })
            menu.addItem(DeliveryAction("平台默认…") { adjust(item.platformId, .platformSpeaker(item.platformId)) })
            retry.menu = menu
            views.append(retry)
        }
        return column(views, gap: 5)
    }
}

@MainActor
private final class DeliveryAction: NSMenuItem {
    private let handler: () -> Void

    init(_ title: String, handler: @escaping () -> Void) {
        self.handler = handler
        super.init(title: title, action: #selector(invoke), keyEquivalent: "")
        target = self
    }

    @available(*, unavailable)
    required init(coder: NSCoder) { fatalError() }

    @objc private func invoke() { handler() }
}
