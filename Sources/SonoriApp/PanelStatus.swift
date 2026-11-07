import Foundation

/// 勿扰 as the panel sees it: off, switched on by hand, or the timed mute that lifts itself (#306).
enum QuietMode: Equatable {
    case off, manual, timed(until: Date)
    /// The 「勿扰」 menu item's spoken value.
    func menuValue(now: Date) -> String {
        switch self {
        case .off: "已关闭"
        case .manual: "已开启"
        case .timed(let until): "已开启，约 \(Self.minutesLeft(until: until, now: now)) 分钟后自动关闭"
        }
    }
    static func minutesLeft(until: Date, now: Date) -> Int { max(1, Int((until.timeIntervalSince(now) / 60).rounded(.up))) }
}

/// The report that failed to play and why, kept beside the `.failed` phase until the next lifecycle (#307).
struct PlaybackFailure: Equatable {
    let reportID: String
    let message: String
}

/// The panel's headline, its resting card line and the headline's spoken value, derived from typed
/// state in one place so the three never disagree (#305, #307, #308). A report being read keeps its own card.
struct PanelStatus: Equatable {
    let headline: String
    /// The card's one line while nothing is being read; nil while the report card is showing.
    let line: String?
    let accessibilityValue: String
    /// The report 「重试」 re-enqueues; only set by a playback failure.
    let retryReportID: String?

    static func resolve(reading: Bool, phase: PlaybackPhase, failure: PlaybackFailure?, isPaused: Bool, pending: Int,
                        quiet: QuietMode, quietUntilHour: Int?, now: Date) -> PanelStatus {
        if reading { return PanelStatus(headline: "正在播报", line: nil, accessibilityValue: phase.accessibilityText(now: now), retryReportID: nil) }
        if case .failed = phase {
            let line = failure?.message ?? phase.statusText(now: now) ?? "播放失败"
            return resting("播放失败", line, retry: failure?.reportID)
        }
        if isPaused { return resting("已暂停", pending > 0 ? "已暂停，\(pending) 条待播；按「继续」播放" : "已暂停；新回报先排队，按「继续」播放") }
        switch quiet {
        case .manual: return resting("勿扰", "勿扰中，回报先排队")
        case .timed(let until): return resting("静音中", "静音中，约 \(QuietMode.minutesLeft(until: until, now: now)) 分钟后恢复；回报先排队")
        case .off: break
        }
        if let quietUntilHour { return resting("勿扰", String(format: "勿扰到 %02d:00", quietUntilHour)) }
        if pending > 0 { return resting("等待播放", "\(pending) 条等待播放") }
        return resting("安静", "安静，等下一条回报")
    }
    private static func resting(_ headline: String, _ line: String, retry: String? = nil) -> PanelStatus {
        PanelStatus(headline: headline, line: line, accessibilityValue: line, retryReportID: retry)
    }
}

/// The panel's mute button: its visible title is the action pressing it performs, and it is
/// disabled while 勿扰 was switched on by hand, which has no end to shorten (#306).
struct MuteControl: Equatable {
    let title: String
    let accessibilityLabel: String
    let accessibilityValue: String
    let enabled: Bool
    @MainActor static func resolve(quiet: QuietMode, now: Date) -> MuteControl {
        switch quiet {
        case .off: MuteControl(title: "静音 15 分", accessibilityLabel: "静音 15 分钟", accessibilityValue: "未静音", enabled: true)
        case .manual: MuteControl(title: "静音 15 分", accessibilityLabel: "静音 15 分钟", accessibilityValue: "勿扰中，在下方「勿扰」关闭", enabled: false)
        // The countdown stays in the card line and the spoken value: with it the title no longer fits the button.
        case .timed(let until):
            MuteControl(title: "取消静音", accessibilityLabel: "取消静音",
                        accessibilityValue: "剩余 " + MenuBarPanel.countdown(until: until, now: now), enabled: true)
        }
    }
}
