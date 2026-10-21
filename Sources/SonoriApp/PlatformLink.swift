import SonoriCore

/// A platform's hook standing, from typed states only: the lineup sidebar, the setup card,
/// 设置 › 平台 and the receive notice all read this one value (#239).
enum PlatformLink: Equatable {
    case awaitingOptIn, turnedOff, hookInstalled, hookReceived, unlinked
    /// No hook file to install: the platform reaches Sonori through its own plugin (dsh).
    case external
    /// Nothing to install: Sonori reads the platform's own client cache (Grok Bot).
    case watching
    /// Set up: the hook is in place or reports have reached Sonori from this platform.
    var isLinked: Bool { self == .hookReceived || self == .hookInstalled || self == .watching }
    var label: String { label(reportCount: nil) }
    /// With a count, 「已收到 3 条 Hook 回报」 for the settings page.
    func label(reportCount: Int?) -> String {
        switch self {
        case .awaitingOptIn: "未启用"
        case .turnedOff: "已停用"
        case .hookInstalled: "Hook 已安装 · 等待首条回报"
        case .hookReceived: reportCount.map { "已收到 \($0) 条 Hook 回报" } ?? "已收到 Hook 回报"
        case .unlinked: "未安装 Hook"
        case .external: "等待首条回报 · 由 dsh 插件接入"
        case .watching: "等待首条回报 · 本机监听中"
        }
    }
    static func resolve(enabled: Bool, awaitsOptIn: Bool, hasReports: Bool, hookInstalled: Bool, installable: Bool, watched: Bool = false) -> PlatformLink {
        if !enabled { return awaitsOptIn ? .awaitingOptIn : .turnedOff }
        if hasReports { return .hookReceived }
        if watched { return .watching }
        if !installable { return .external }
        return hookInstalled ? .hookInstalled : .unlinked
    }
    @MainActor static func resolve(_ platform: Platform, model: AppModel, store: InboxStore) -> PlatformLink {
        resolve(enabled: model.sourceEnabled(platform.id), awaitsOptIn: model.awaitsOptIn(platform.id),
                hasReports: store.snapshot.reports.contains { $0.agent.source == platform.id },
                hookInstalled: model.hookInstalled(platform.id), installable: HookInstaller.hookFile(for: platform.id) != nil,
                watched: platform.id == GrokBotCache.source || platform.id == HerdrFeed.source)
    }
    /// The receive notice while no action notice is showing: the same facts as the sidebar.
    static func notice(_ links: [PlatformLink]) -> String {
        if links.contains(.hookReceived) { return "已收到 Hook 回报。" }
        if links.contains(where: \.isLinked) || links.contains(.external) { return "Hook 已安装，等待首条回报。" }
        return "在设置 › 平台安装接入，再发送一条测试任务。"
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
        case .external: return "下一步：用 dsh 安装 \(name) 插件"
        default: return "下一步：安装 \(name) 的 Hook"
        }
    }
}
