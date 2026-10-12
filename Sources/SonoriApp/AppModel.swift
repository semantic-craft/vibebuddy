import AppKit
import SonoriCore
import Combine

@MainActor final class AppModel: ObservableObject {
    let capsule = CapsuleController()
    @Published private(set) var scheduledDoNotDisturb = false
    @Published var manualDoNotDisturb = false {
        didSet { player.doNotDisturb = manualDoNotDisturb; if manualDoNotDisturb { capsule.hide() } }
    }
    let store: InboxStore
    let voiceServices: VoiceServices
    let player: PlaybackController
    @Published var notice = "连接一个 Codex 会话，开始接收回报。"
    @Published var sourceStatus: [String: String] = [:]
    private var task: Task<Void, Never>?
    private var readyPaths = Set<String>()
    private var lastPoll: [String: Date] = [:]
    private var stamps: [String: String] = [:]
    init(store: InboxStore, startMonitoring: Bool = true, voiceServices: VoiceServices = VoiceServices()) {
        self.store = store; self.voiceServices = voiceServices; player = PlaybackController(store: store, services: voiceServices)
        scheduledDoNotDisturb = store.snapshot.isQuiet(at: .now)
        player.onReportPlayback = { [weak self] job in
            guard let self, !self.manualDoNotDisturb, !self.store.snapshot.isQuiet(at: .now),
                  UserDefaults.standard.object(forKey: "showTopCapsule") as? Bool ?? true else { return }
            let voiceName = PlaybackController.voices.first { $0.identifier == job.voice.voiceID }?.name ?? job.voice.voiceID
            self.capsule.show(name: "\(job.name) · \(voiceName)", text: job.preparedText ?? job.text)
        }
        if !store.snapshot.connections.isEmpty {
            notice = "已恢复 \(store.snapshot.reports.count) 条回报；离线补收静默进行。" + (store.snapshot.paused ? "队列已暂停，点击继续恢复。" : "新回报按播报偏好处理。")
        }
        guard startMonitoring else { return }
        task = Task { [weak self] in
            while !Task.isCancelled {
                if let self {
                    let quiet = self.store.snapshot.isQuiet(at: .now)
                    if self.scheduledDoNotDisturb != quiet { self.scheduledDoNotDisturb = quiet }
                    if quiet { self.capsule.hide() }
                    self.player.pump()
                    await self.poll()
                }
                try? await Task.sleep(for: .seconds(3))
            }
        }
    }
    func perform(_ action: () throws -> Void) {
        do { try action() } catch { notice = "操作未保存：\(error)" }
    }
    func connect(source: String = "codex") {
        let panel = NSOpenPanel()
        panel.title = "连接 \(sourceLabel(source))"
        panel.message = source == "grok-bot-cache" ? "选择 Grok Bot 客户端的直接会话缓存 .blob；同时只读同账号名册以确认作者。不读取登录凭据，不跟随账号切换。首次补收静默。" : "只读所选会话。Antigravity 同时读取配套全文日志和空闲状态数据库，不启动或控制来源应用。首次与重启补收静默入箱。"
        panel.allowedContentTypes = [.init(filenameExtension: source == "codex" ? "jsonl" : source == "antigravity" ? "db" : "blob") ?? .data]
        if source == "yobiru" {
            panel.message = "选择现有 Yobiru inbox 中的一条已认证回报，下一步确认主机和 from_agent。只读接入，不更改接收器或回执；batch / none 保持静默。"
            panel.allowedContentTypes = [.json]
        }
        panel.canChooseDirectories = false; panel.allowsMultipleSelection = false
        let home = FileManager.default.homeDirectoryForCurrentUser
        let base = home.appendingPathComponent(source == "yobiru" ? ".tailmsg/inbox" : source == "codex" ? ".codex/sessions" : source == "antigravity" ? ".gemini/antigravity-cli/conversations" : "Library/Application Support/Grok Bot/sand-client-persistence")
        panel.directoryURL = FileManager.default.fileExists(atPath: base.path) ? base : home
        panel.begin { [weak self] response in
            guard response == .OK, let url = panel.url else { return }
            Task { @MainActor in await self?.attach(url, source: source) }
        }
    }
    func attach(_ url: URL, source: String = "codex") async {
        // Local installation is an explicit scope, not a claim to know the signed-in account.
        let scope = "local:\(NSUserName()):\(source == "codex" ? "codex-rollout" : "antigravity-cli")"
        do {
            let batch = try await Task.detached {
                if source == "yobiru" { return try YobiruSource.read(url: url) }
                if source == "grok-bot-cache" { return try BotCacheSource.read(url: url) }
                if source == "antigravity" { return try AntigravitySource.read(database: url, scope: scope) }
                return try CodexSource.read(url: url, scope: scope)
            }.value
            if source == "yobiru" {
                let alert = NSAlert()
                alert.messageText = "确认 Yobiru 声音身份"
                alert.informativeText = "绑定：\(batch.displayName ?? batch.identity.stableAgentID)\n仅接收此已认证主机的此 from_agent。发送者自选的 agent 名称不是额外身份认证。首次及离线补收静默，不执行消息内容。"
                alert.addButton(withTitle: "绑定并接入"); alert.addButton(withTitle: "取消")
                guard alert.runModal() == .alertFirstButtonReturn else { return }
            }
            if !store.snapshot.agents.contains(where: { $0.id == batch.identity }) {
                guard let voice = PlaybackController.defaultVoice else { notice = "未检测到系统声音，请先在 macOS 下载声音。"; return }
                var profile = AgentProfile(id: batch.identity, name: batch.displayName ?? "\(sourceLabel(source)) · \(batch.identity.stableAgentID.suffix(6))", voice: voice)
                if let department = batch.department, !department.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { profile.department = department }
                try store.save(profile)
            }
            let connection = SourceConnection(path: url.path, scope: batch.identity.accountScope, sessionID: batch.identity.stableAgentID, source: source)
            var count = 0
            for report in batch.reports { if try store.receive(report, historical: true) { count += 1 } }
            try store.update { state in
                if !state.connections.contains(where: { $0.path == url.path }) { state.connections.append(connection) }
            }
            notice = "已接入，补收 \(count) 条（不自动播放）。" + (store.snapshot.paused ? "点击继续开启待播队列。" : "新回报按播报偏好处理。")
            // Next poll also baselines: anything arriving across the connection boundary stays quiet.
        } catch { notice = "无法接入：\(error)。文件可能不支持、无权限或缺少明确轮次记录。" }
    }
    func disconnect(_ connection: SourceConnection) {
        perform { try store.update { $0.connections.removeAll { $0.path == connection.path } } }
        readyPaths.remove(connection.path); stamps.removeValue(forKey: connection.path)
        sourceStatus.removeValue(forKey: connection.path)
    }
    func isConnected(_ profile: AgentProfile) -> Bool {
        store.snapshot.connections.contains {
            $0.sessionID == profile.id.stableAgentID && $0.scope == profile.id.accountScope && $0.kind == profile.id.source && readyPaths.contains($0.path)
        }
    }
    func sourceLabel(_ source: String) -> String {
        switch source { case "yobiru": "Yobiru（可选）"; case "antigravity": "Antigravity CLI"; case "grok-bot-cache": "Bot（Grok 缓存）"; default: "Codex" }
    }
    func poll(now: Date = .now) async {
        for connection in store.snapshot.connections {
            do {
                let resumed = lastPoll[connection.path].map { now.timeIntervalSince($0) > 15 } ?? false
                lastPoll[connection.path] = now
                let stamp = SourceReader.fingerprint(connection)
                if !resumed, readyPaths.contains(connection.path), stamps[connection.path] == stamp { continue }
                let batch = try await Task.detached {
                    try SourceReader.read(connection)
                }.value
                guard store.snapshot.connections.contains(where: { $0.path == connection.path }) else { continue }
                let historical = resumed || !readyPaths.contains(connection.path)
                var added = 0
                for report in batch.reports { if try store.receive(report, historical: historical || (["grok-bot-cache", "yobiru"].contains(connection.kind) && now.timeIntervalSince(connection.kind == "yobiru" ? report.receivedAt : report.occurredAt) > 30)) { added += 1 } }
                readyPaths.insert(connection.path); stamps[connection.path] = stamp
                sourceStatus[connection.path] = "已连接 · \(batch.reports.count) 条来源回报" + (connection.kind == "antigravity" ? "（仅最新可验证终态）" : connection.kind == "grok-bot-cache" ? "（所选缓存范围）" : "")
                if added > 0 {
                    let unqueued = store.snapshot.reports.filter { $0.playback == .unplayed }.count
                    notice = historical ? "离线补收 \(added) 条，未自动播报。" : "收到 \(added) 条新回报；收件箱另有 \(unqueued) 条未入队，可手动选择。"
                }
            } catch {
                // Recovery is a new baseline; never burst-play reports accumulated while unavailable.
                readyPaths.remove(connection.path)
                sourceStatus[connection.path] = "读取失败：\(error)；恢复后静默补收"
            }
        }
    }
}
