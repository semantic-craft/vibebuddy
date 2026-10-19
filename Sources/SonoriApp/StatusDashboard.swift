import AppKit
import Combine
import IOKit.pwr_mgt
import IOKit.ps
import SonoriCore

@MainActor final class StatusDashboard: ObservableObject {
    @Published private(set) var facts: [StatusFact] = []
    @Published private(set) var error: String?
    /// Runtime health rows (#141); display only, never spoken.
    @Published private(set) var health: [HealthMetric] = []
    @Published var keepAwake = false { didSet { defaults.set(keepAwake, forKey: "status.keepAwake"); updateAwake() } }
    @Published var manualTaskActive = false { didSet { updateAwake() } }
    @Published var soundEnabled = false { didSet { defaults.set(soundEnabled, forKey: "status.sound") } }
    @Published var readConfiguration = false { didSet { defaults.set(readConfiguration, forKey: "status.readConfig"); configuration = []; lastConfig = .distantPast } }
    let isolated: Bool
    let journal: StatusJournal
    let healthMonitor: RuntimeHealthMonitor?
    private let defaults: UserDefaults
    private let activity: () -> (queued: Int, playing: Bool, quiet: Bool)
    private let writerOwned: Bool
    /// How the inbox opened this run (#137): on SQLite, or on JSON with the reason.
    private let storage: (database: Bool, notice: String?)
    /// The latest cold-zone trim of the inbox (#138); nil hides the row.
    private let coldTrim: () -> InboxColdTrim?
    private let localYobiru: () -> (configured: Int, readable: Int, failed: Int)
    private let awake: ActivityAwakeController
    private var gate = StatusChangeGate()
    private var task: Task<Void, Never>?
    private var tokens: [NSObjectProtocol] = []
    private var configuration: [StatusFact] = []
    private var lastConfig = Date.distantPast
    private var configRevision: String?
    private var configChanges = 0
    private var lockState: Bool?
    private var powerEvent = "尚未观察到本进程启动后的睡眠事件"
    init(directory: URL, isolated: Bool, defaults: UserDefaults, writerOwned: Bool,
         localYobiru: @escaping () -> (configured: Int, readable: Int, failed: Int) = { (0,0,0) },
         health: RuntimeHealthMonitor? = nil,
         storage: (database: Bool, notice: String?) = (false, nil),
         coldTrim: @escaping () -> InboxColdTrim? = { nil },
         activity: @escaping () -> (queued: Int, playing: Bool, quiet: Bool)) {
        self.healthMonitor = health
        self.storage = storage
        self.coldTrim = coldTrim
        self.isolated = isolated; self.defaults = defaults; self.activity = activity; self.writerOwned = writerOwned; self.localYobiru = localYobiru
        journal = StatusJournal(url: directory.appendingPathComponent("status/status.json"))
        awake = ActivityAwakeController(acquire: {
            if isolated { return 1 }
            var id: IOPMAssertionID = 0
            let code = IOPMAssertionCreateWithName(kIOPMAssertionTypePreventUserIdleSystemSleep as CFString,
                IOPMAssertionLevel(kIOPMAssertionLevelOn), "Sonori local task activity" as CFString, &id)
            return code == kIOReturnSuccess ? id : nil
        }, release: { id in isolated || IOPMAssertionRelease(id) == kIOReturnSuccess })
        keepAwake = defaults.bool(forKey: "status.keepAwake")
        soundEnabled = defaults.bool(forKey: "status.sound")
        readConfiguration = defaults.bool(forKey: "status.readConfig")
    }
    func start() {
        healthMonitor?.start()
        if !isolated {
            for (name, text) in [(NSWorkspace.willSleepNotification, "已观察到系统将睡眠通知"), (NSWorkspace.didWakeNotification, "已观察到系统唤醒通知")] {
                tokens.append(NSWorkspace.shared.notificationCenter.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                    Task { @MainActor in self?.powerEvent = text }
                })
            }
            for (name, locked) in [("com.apple.screenIsLocked", true), ("com.apple.screenIsUnlocked", false)] {
                tokens.append(DistributedNotificationCenter.default().addObserver(forName: .init(name), object: nil, queue: .main) { [weak self] _ in
                    Task { @MainActor in self?.lockState = locked }
                })
            }
        }
        task = Task { [weak self] in
            while !Task.isCancelled {
                await self?.refresh()
                guard let interval = self?.refreshInterval else { return }
                let nap = Task { _ = try? await Task.sleep(for: .seconds(interval)) }
                self?.nap = nap
                await nap.value
            }
        }
    }
    /// 3 s while the status panel is on screen; 15 s otherwise, which still keeps the
    /// awake assertion and change sounds within seconds of the queue changing, while the
    /// menu-bar app no longer wakes every 3 s for a panel nobody is looking at.
    static let visibleInterval: TimeInterval = 3
    static let hiddenInterval: TimeInterval = 15
    private var visiblePanels = 0
    private var nap: Task<Void, Never>?
    var refreshInterval: TimeInterval { visiblePanels > 0 ? Self.visibleInterval : Self.hiddenInterval }
    /// An opened panel refreshes at once instead of showing facts up to 15 s old.
    func panelAppeared() { visiblePanels += 1; nap?.cancel() }
    func panelDisappeared() { visiblePanels = max(0, visiblePanels - 1) }
    func stop() {
        task?.cancel(); task = nil; nap?.cancel(); awake.stop(); healthMonitor?.stop()
        for token in tokens { NSWorkspace.shared.notificationCenter.removeObserver(token); DistributedNotificationCenter.default().removeObserver(token) }
        tokens = []
    }
    private func updateAwake() {
        let a = activity()
        awake.update(enabled: keepAwake, active: manualTaskActive || a.queued > 0 || a.playing, now: .now)
    }
    func refresh(now: Date = .now) async {
        let a = activity()
        awake.update(enabled: keepAwake, active: manualTaskActive || a.queued > 0 || a.playing, now: now)
        // The sampler keeps its own 60 s cadence and clock; breaches only update this list.
        if let healthMonitor, await healthMonitor.sampleIfDue() { health = healthMonitor.sampler.metrics }
        if readConfiguration && !isolated && now.timeIntervalSince(lastConfig) >= 30 {
            lastConfig = now
            let home = FileManager.default.homeDirectoryForCurrentUser
            let result = await Task.detached { StatusConfigReader.sample(home: home) }.value
            if readConfiguration {
                if let previous = configRevision, previous != result.revision { configChanges += 1 }
                configRevision = result.revision
                configuration = result.facts + [StatusFact("config-changes", "模型与执行", "配置变化", .observed,
                    "本进程检测到 \(configChanges) 次相关配置变化", "只比较非秘密配置白名单", "变化不代表已部署或正在生效；请对照实际执行。", "内存比较配置摘要；文件只保存次数，不保存摘要或标识")]
            }
        }
        var items = isolated ? Self.fixture : hostFacts()
        items += [StatusFact("own-assertion", "本机与保活", "Sonori 保活", awake.failed ? .mismatch : !keepAwake ? .disabled : .observed,
            awake.failed ? "系统断言操作失败；释放状态请核对" : !keepAwake ? "已关闭" : awake.ownedID == nil ? "等待已知活动" : awake.releaseAt == nil ? "持有自己的系统断言" : "活动已结束，约 2 分钟后释放",
            "只持有自己的断言；不阻止用户主动睡眠", "仅覆盖本地队列／播报和手动确认的任务；不接管外部会话。", isolated ? "隔离 mock，未创建真实断言" : "IOPMAssertion 返回值与本进程拥有的 ID"),
            StatusFact("sonori-queue", "接收与桥接", "Sonori 队列", a.queued >= 10 ? .mismatch : .observed,
                "待播 \(a.queued) 条；\(a.playing ? "正在播报" : "未播报")", "队列低于 10 条上限", "积压时检查暂停、声音服务及语言失败；不自动重播。", "当前进程收件箱计数，不含正文"),
            StatusFact("own-lock", "接收与桥接", "Sonori 写锁", writerOwned ? .observed : .unknown,
                writerOwned ? "启动时成功取得独占写锁" : "未取得本进程持锁证据", "一个 Sonori 写入者", "无法取得时停止写入，保留原文件。", "StoreLease 实际成功结果；不探测其他程序的锁")]
        items.append(Self.storageFact(storage))
        if let trim = Self.trimFact(coldTrim()) { items.append(trim) }
        if !isolated {
            items += readConfiguration ? configuration : Self.configUnknown
        }
        let local = localYobiru()
        items.append(StatusFact("yobiru-local", "接收与桥接", "Yobiru 本机读取视角", local.failed > 0 ? .mismatch : local.readable > 0 ? .observed : .unknown,
            "Sonori 配置 \(local.configured) 个连接；最近可读 \(local.readable)，失败 \(local.failed)",
            "本机读取与远端投递分别验证", "连接配置本身不是健康证明；此处不代表 receiver 或远端状态。", isolated ? "隔离 fixture 计数" : "已有 Sonori 来源适配器状态计数；面板不追加正文读取"))
        items += Self.unverified
        facts = items
        let decision = gate.sample(items, now: now)
        if decision.commit || error != nil {
            do { _ = try journal.record(items, now: now); error = nil }
            catch { self.error = "状态文件保存失败，内存状态仍可查看。" }
            if error == nil && decision.sound && soundEnabled && !isolated && !a.quiet && !a.playing { NSSound(named: "Pop")?.play() }
        }
    }
    private func hostFacts() -> [StatusFact] {
        var power = "电源来源未知"
        if let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(), let source = IOPSGetProvidingPowerSourceType(info)?.takeUnretainedValue() {
            let value = source as String
            if value == kIOPSACPowerValue { power = "外接电源" }
            else if value == kIOPSBatteryPowerValue { power = "电池供电" }
        }
        var assertions: Unmanaged<CFDictionary>?
        let result = IOPMCopyAssertionsStatus(&assertions)
        let values = assertions?.takeRetainedValue() as? [String: Any]
        let idle = values?[kIOPMAssertionTypePreventUserIdleSystemSleep] as? Int
        let app = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.if.Amphetamine")
        return [StatusFact("power", "本机与保活", "Mac 电源与睡眠", .observed, power + "；" + powerEvent,
            "电源和睡眠事件有本机证据", "心跳缺失不能证明睡眠；断言也不能阻止强制睡眠。", "IOPowerSources 与 NSWorkspace 事件"),
            StatusFact("lock", "本机与保活", "锁屏", lockState == nil ? .unknown : .observed,
                lockState.map { $0 ? "本进程观察到锁屏通知" : "本进程观察到解锁通知" } ?? "启动后尚未观察到锁屏／解锁事件",
                "只报告实际观察到的事件", "不从无输入或远端离线推断锁屏；通知并非持续状态探针。", "分布式屏幕通知；初始状态未知"),
            StatusFact("assertions", "本机与保活", "系统睡眠断言", result == kIOReturnSuccess && idle != nil ? .observed : .unknown,
                idle.map { $0 > 0 ? "系统报告有防空闲睡眠断言" : "系统报告无防空闲睡眠断言" } ?? "系统断言状态不可读",
                "区分系统总状态与 Sonori 自己持有的断言", "不结束其他程序断言。", "IOPMCopyAssertionsStatus 聚合值；不导出进程身份"),
            StatusFact("amphetamine", "本机与保活", "Amphetamine", app == nil ? .unknown : .observed,
                app == nil ? "未检测到 App；会话状态未知" : "已检测到 App；外部会话归属未知",
                "不接管或结束外部会话", "5.3.2 无归属 API；Sonori 只使用独立系统断言，不发送 Apple Events。", "本机 App 注册信息；没有 start/end，也未请求自动化权限")]
    }
    /// A failed v4 migration keeps the store on JSON; say so and why, every refresh (#137).
    static func storageFact(_ storage: (database: Bool, notice: String?)) -> StatusFact {
        if let notice = storage.notice {
            return StatusFact("inbox-storage", "接收与桥接", "收件箱存储", .mismatch, "仍在使用 JSON：\(notice)",
                "SQLite 收件箱（inbox.sqlite）", "原 JSON 文件未改动、未删除；下次启动自动重试迁移。", "本进程打开收件箱的实际结果")
        }
        return StatusFact("inbox-storage", "接收与桥接", "收件箱存储", storage.database ? .observed : .unknown,
            storage.database ? "SQLite（inbox.sqlite，WAL）" : "JSON（未请求 SQLite）", "SQLite 收件箱（inbox.sqlite）",
            "旧 JSON 迁移后改名为 .migrated-<时间> 备份，不删除。", "本进程打开收件箱的实际结果")
    }
    /// "已裁剪 N 条，最早保留到 某日" after a cold-zone trim; no row without one (#138).
    static func trimFact(_ trim: InboxColdTrim?) -> StatusFact? {
        guard let trim, trim.removed > 0 || trim.removedProfiles > 0 else { return nil }
        let earliest = trim.earliest.map { "最早保留到 " + trimDate.string(from: $0) } ?? "目前没有保留的回报"
        let profiles = trim.removedProfiles > 0 ? "，清理 \(trim.removedProfiles) 个档案" : ""
        return StatusFact("inbox-trim", "接收与桥接", "历史裁剪", .observed, "已裁剪 \(trim.removed) 条\(profiles)，\(earliest)",
            "只保留最近 \(InboxRetention.SessionLimits.live.sessions) 个会话，每个会话最新 \(InboxRetention.SessionLimits.live.reportsPerSession) 条回报", "新回报到来时删除同一会话更早的回报；更早的会话连同阵容条目一起移除。待播回报和置顶说话者不受影响。",
            "收件箱最近一次冷区裁剪记录")
    }
    private static let trimDate: DateFormatter = {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "zh_CN")
        formatter.calendar = Calendar(identifier: .gregorian)
        formatter.dateFormat = "yyyy年M月d日"
        return formatter
    }()
    static let configUnknown = [StatusFact("config", "接收与桥接", "本机配置观察", .disabled, "只读配置观察已关闭", "用户开启后读取固定白名单", "可开启本机配置观察；不会读取正文、密钥或真实会话。", "产品开关状态")]
    static let unverified = [
        StatusFact("remote", "接收与桥接", "Yobiru 远端视角", .unknown, "未取得远端确认", "本地接收与远端投递分别有证据", "需来自对应接收端的证据；不从本机配置或缺失心跳推断。", "没有远端采样或消息读取"),
        StatusFact("network", "接收与桥接", "Tailnet / DERP", .unknown, "未验证当前直连或中继路径", "实际路径与端到端可达性分开验证", "本面板不发网络探针；检查实际传输时的双方证据。", "配置和进程存在均不作为网络健康证明"),
        StatusFact("codex-permission", "模型与执行", "Codex 实际权限", .unknown, "未读取当前会话权限", "以执行会话实际授权为准", "配置文件不能证明正在运行的会话权限；不自动提权。", "未读取真实 Codex 会话或配置")]
    static let fixture: [StatusFact] = [
        StatusFact("power", "本机与保活", "Mac 电源与睡眠", .observed, "外接电源；已观察到唤醒通知", "电源和睡眠事件有本机证据", "心跳缺失不等于睡眠。", "隔离合成事件"),
        StatusFact("lock", "本机与保活", "锁屏", .unknown, "启动后尚未观察到屏幕事件", "只有事件到达才报告", "未知不等于已锁屏。", "隔离合成事件"),
        StatusFact("assertions", "本机与保活", "系统睡眠断言", .observed, "模拟：其他程序持有断言", "只释放自己的断言", "不接管其他程序。", "隔离 mock"),
        StatusFact("amphetamine", "本机与保活", "Amphetamine", .observed, "模拟：已有外部会话；不接管", "外部会话保持原样", "使用 Sonori 独立系统断言。", "隔离 mock，无 Apple Events"),
        StatusFact("receiver", "接收与桥接", "接收身份", .observed, "模拟：已配置 Codex agent", "实际接收身份匹配", "配置不代表真实投递。", "隔离配置夹具"),
        StatusFact("wake", "接收与桥接", "Wake 限流", .mismatch, "模拟：投递等待限流窗口", "允许后再唤醒", "等待窗口，不提高权限。", "隔离明确限流事件"),
        StatusFact("bridge", "接收与桥接", "Helios 桥接与入口", .observed, "模拟：入口形状有效，运行未验证", "有效入口且实际接受投递", "分别检查桥接与入口。", "隔离配置夹具"),
        StatusFact("bridge-lock", "接收与桥接", "桥接写锁", .unknown, "持有者未验证", "实际单写入者", "不以锁文件存在推断。", "隔离夹具"),
        StatusFact("magpie", "模型与执行", "Magpie 兜底", .observed, "模拟配置：GPT → Cursor Grok → Grok", "配置与实际兜底分别验证", "配置变化进入台账，不宣称真实切换。", "隔离非秘密路由类别")]
    /// Status ledger plus the same runtime health rows the panel shows (#141).
    var exportText: String {
        guard let sampler = healthMonitor?.sampler else { return journal.markdown }
        return journal.markdown + "\n" + sampler.markdown
    }
    func exportMarkdown() {
        let panel = NSSavePanel(); panel.nameFieldStringValue = "sonori-status.md"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do { try exportText.write(to: url, atomically: true, encoding: .utf8) }
        catch { self.error = "导出台账失败。" }
    }
}
