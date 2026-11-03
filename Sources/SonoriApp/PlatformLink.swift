import SonoriCore

/// A platform's hook standing, from typed states only: the lineup sidebar, the setup card,
/// 设置 › 平台 and the receive notice all read this one value (#239).
enum PlatformLink: Equatable {
    case awaitingOptIn, turnedOff, hookInstalled, hookReceived, unlinked
    /// No hook file to install: DSH is observed read-only through its session files.
    case external
    /// Nothing to install: Sonori reads the platform's own client cache (Grok Bot).
    case watching, awaitingPlugin
    /// Set up: the hook is in place or reports have reached Sonori from this platform.
    var isLinked: Bool { self == .hookReceived || self == .hookInstalled || self == .watching }
    var label: String { label(reportCount: nil) }
    /// With a count, 「已收到 3 条回报」 for the settings page.
    func label(reportCount: Int?) -> String {
        switch self {
        case .awaitingOptIn: "未启用"
        case .turnedOff: "已停用"
        case .hookInstalled: "Hook 已安装 · 等待首条回报"
        case .hookReceived: reportCount.map { "已收到 \($0) 条回报" } ?? "已收到回报"
        case .unlinked: "未安装 Hook"
        case .external: "等待新任务完成 · 只读监听"
        case .watching: "等待首条回报 · 本机监听中"
        case .awaitingPlugin: "等待 Cindy 回报"
        }
    }
    /// The symbol beside the label in 设置 › 平台: one per standing, so DSH's row no longer carries the
    /// listener's log line next to an open switch (#313).
    var symbol: String {
        switch self {
        case .awaitingOptIn, .turnedOff: "pause.circle"
        case .unlinked: "minus.circle"
        case .external: "doc.text.magnifyingglass"
        case .hookInstalled, .hookReceived, .watching, .awaitingPlugin: "antenna.radiowaves.left.and.right"
        }
    }
    /// The settings row offers one action, only while the platform is on but cannot report yet
    /// (AgentDock's `needsHand` rule, `src/settings.ts:371-377`); the switch covers the rest (#311).
    var offersInstall: Bool { self == .unlinked }
    static func resolve(enabled: Bool, awaitsOptIn: Bool, hasReports: Bool, hookInstalled: Bool, installable: Bool, watched: Bool = false, plugin: Bool = false) -> PlatformLink {
        if !enabled { return awaitsOptIn ? .awaitingOptIn : .turnedOff }
        if hasReports { return .hookReceived }
        if watched { return .watching }
        if plugin { return .awaitingPlugin }
        if !installable { return .external }
        return hookInstalled ? .hookInstalled : .unlinked
    }
    @MainActor static func resolve(_ platform: Platform, model: AppModel, store: InboxStore) -> PlatformLink {
        return resolve(enabled: model.sourceEnabled(platform.id), awaitsOptIn: model.awaitsOptIn(platform.id),
                hasReports: store.snapshot.reports.contains { $0.agent.source == platform.id },
                hookInstalled: model.hookInstalled(platform.id), installable: HookInstaller.hookFile(for: platform.id) != nil,
                watched: platform.id == GrokBotCache.source || platform.id == HerdrFeed.source, plugin: platform.id == CindyHook.source)
    }
}

/// "已接入 N/M 个平台" over the sidebar's platforms. A platform the user turned off is left
/// out, so switching one off on purpose does not leave a step that never goes away.
struct LineupSetupProgress {
    let linked: Int
    let total: Int
    let next: (platform: Platform, link: PlatformLink)
    /// nil once every counted platform is linked, which hides the card.
    init?(_ platforms: [(Platform, PlatformLink)]) {
        let counted = platforms.filter { $0.1 != .turnedOff }
        guard let next = counted.first(where: { !$0.1.isLinked }) else { return nil }
        linked = counted.filter { $0.1.isLinked }.count; total = counted.count; self.next = next
    }
    var nextStep: String {
        let name = next.platform.name
        switch next.link {
        case .awaitingOptIn: return "下一步：在设置里启用 \(name)"
        case .external: return "下一步：在 \(name) 完成一条新任务"
        case .awaitingPlugin: return "下一步：在 Cindy 导入 Sonori 插件并完成一条新任务"
        default: return "下一步：安装 \(name) 的 Hook"
        }
    }
}

/// The menu panel while no report is in memory. Reports do not survive a relaunch (DECISIONS
/// 「正文只在内存」), so a set-up Mac shows this at every start: it is told what is connected,
/// not asked to install again.
struct MenuEmptyState: Equatable {
    let title: String
    let symbol: String
    let detail: String
    /// The button opens 设置 › 平台 either way; its wording says whether a step is still needed.
    let action: String

    /// Connected: a hook in place, a watched cache or socket, or a read-only listener turned on.
    static func resolve(_ platforms: [(platform: Platform, link: PlatformLink)]) -> MenuEmptyState {
        let connected = platforms.filter { $0.link.isLinked || $0.link == .external }.map(\.platform.name)
        if connected.isEmpty, platforms.contains(where: { $0.link == .awaitingPlugin }) {
            return MenuEmptyState(title: "等待 Cindy 回报", symbol: "tray", detail: "在 Cindy 导入 Sonori 插件，再完成一条新任务。", action: "设置平台…")
        }
        guard !connected.isEmpty else {
            return MenuEmptyState(title: "等待第一条回报", symbol: "tray", detail: "安装平台 Hook，接收第一条回报。", action: "设置平台…")
        }
        let names = connected.count > 3 ? connected.prefix(2).joined(separator: "、") + " 等 \(connected.count) 个平台" : connected.joined(separator: "、")
        return MenuEmptyState(title: "已接入 " + names, symbol: "dot.radiowaves.left.and.right",
                              detail: "新任务开始和完成时会播报，最近几条列在这里。", action: "查看平台…")
    }
    @MainActor static func resolve(model: AppModel, store: InboxStore) -> MenuEmptyState {
        resolve(Platform.all.map { ($0, PlatformLink.resolve($0, model: model, store: store)) })
    }
}
