import AppKit
import SonoriCore
import Combine

@MainActor final class AppModel: ObservableObject {
    let store: InboxStore
    let player: PlaybackController
    @Published var notice = "连接一个 Codex 会话，开始接收回报。"
    @Published var sourceStatus: [String: String] = [:]
    private var task: Task<Void, Never>?
    private var readyPaths = Set<String>()
    private var stamps: [String: Date] = [:]
    init(store: InboxStore, startMonitoring: Bool = true) {
        self.store = store; player = PlaybackController(store: store)
        if !store.snapshot.connections.isEmpty {
            notice = "已恢复 \(store.snapshot.reports.count) 条回报；离线补收静默进行，待播队列需手动继续。"
        }
        guard startMonitoring else { return }
        task = Task { [weak self] in
            while !Task.isCancelled {
                await self?.poll()
                try? await Task.sleep(for: .seconds(3))
            }
        }
    }
    func perform(_ action: () throws -> Void) {
        do { try action() } catch { notice = "操作未保存：\(error)" }
    }
    func connect() {
        let panel = NSOpenPanel()
        panel.title = "选择要接入的 Codex 会话"
        panel.message = "只读所选 JSONL 文件。首次和重启补收不自动朗读；不读取账号凭据。一个原生会话 ID 对应一个声音档案。"
        panel.allowedContentTypes = [.init(filenameExtension: "jsonl") ?? .data]
        panel.canChooseDirectories = false; panel.allowsMultipleSelection = false
        let home = FileManager.default.homeDirectoryForCurrentUser
        let base = home.appendingPathComponent(".codex/sessions")
        panel.directoryURL = FileManager.default.fileExists(atPath: base.path) ? base : home
        panel.begin { [weak self] response in
            guard response == .OK, let url = panel.url else { return }
            Task { @MainActor in await self?.attach(url) }
        }
    }
    func attach(_ url: URL) async {
        // Local installation is an explicit scope, not a claim to know the signed-in account.
        let scope = "local:\(NSUserName()):codex-rollout"
        do {
            let batch = try await Task.detached { try CodexSource.read(url: url, scope: scope) }.value
            if !store.snapshot.agents.contains(where: { $0.id == batch.identity }) {
                guard let voice = PlaybackController.defaultVoice else { notice = "未检测到系统声音，请先在 macOS 下载声音。"; return }
                try store.save(AgentProfile(id: batch.identity, name: "Codex · \(batch.identity.stableAgentID.suffix(6))", voice: voice))
            }
            let connection = SourceConnection(path: url.path, scope: scope, sessionID: batch.identity.stableAgentID)
            var count = 0
            for report in batch.reports { if try store.receive(report, historical: true) { count += 1 } }
            try store.update { state in
                if !state.connections.contains(where: { $0.path == url.path }) { state.connections.append(connection) }
            }
            notice = "已接入，补收 \(count) 条（不自动播放）。点击继续开启待播队列。"
            // Next poll also baselines: anything arriving across the connection boundary stays quiet.
        } catch { notice = "无法接入：\(error)。文件可能不支持、无权限或缺少明确轮次记录。" }
    }
    func disconnect(_ connection: SourceConnection) {
        perform { try store.update { $0.connections.removeAll { $0.path == connection.path } } }
        readyPaths.remove(connection.path); stamps.removeValue(forKey: connection.path)
        sourceStatus.removeValue(forKey: connection.path)
    }
    func poll() async {
        for connection in store.snapshot.connections {
            do {
                let url = URL(fileURLWithPath: connection.path)
                let stamp = try url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate ?? .distantPast
                if readyPaths.contains(connection.path), stamps[connection.path] == stamp { continue }
                let batch = try await Task.detached {
                    try CodexSource.read(url: url, scope: connection.scope, expectedSession: connection.sessionID)
                }.value
                guard store.snapshot.connections.contains(where: { $0.path == connection.path }) else { continue }
                let historical = !readyPaths.contains(connection.path)
                var added = 0
                for report in batch.reports { if try store.receive(report, historical: historical) { added += 1 } }
                readyPaths.insert(connection.path); stamps[connection.path] = stamp
                sourceStatus[connection.path] = "已连接 · \(batch.reports.count) 条来源回报"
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
