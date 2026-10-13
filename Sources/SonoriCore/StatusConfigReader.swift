import Foundation
import CryptoKit
import CSQLite

public enum StatusConfigReader {
    /// Fixed allowlist, bounded reads; never enumerate message folders or read Codex sessions.
    public static func read(home: URL) -> [StatusFact] { sample(home: home).facts }
    public static func sample(home: URL) -> (facts: [StatusFact], revision: String) {
        func json(_ path: String) -> [String: Any]? {
            let url = home.appendingPathComponent(path)
            var cursor = url
            while cursor.pathComponents.count > home.pathComponents.count {
                guard (try? cursor.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) != true else { return nil }
                cursor.deleteLastPathComponent()
            }
            guard (try? url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true,
                  let handle = try? FileHandle(forReadingFrom: url) else { return nil }
            defer { try? handle.close() }
            guard let data = try? handle.read(upToCount: 1_048_577), data.count <= 1_048_576 else { return nil }
            return try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        }
        var result: [StatusFact] = []
        let cfg = json(".tailmsg/config.json"), bridge = json(".tailmsg/codex-bridge.json")
        let agents = cfg?["agents"] as? [String: Any]
        let codex = agents?["codex"] as? [String: Any]
        result.append(StatusFact("receiver", "接收与桥接", "接收身份", cfg == nil ? .unknown : .observed,
            cfg == nil ? "未取得可读配置" : "配置含 \(agents?.count ?? 0) 个 agent；Codex \(codex == nil ? "未配置" : "已配置")",
            "接收身份与用户选定 agent 一致", "配置只证明声明；实际接收认证需独立验证。", "本机配置白名单字段；未读消息或身份值"))
        let rate = (cfg?["wake_rate"] as? Int).flatMap { (0...86400).contains($0) ? $0 : nil }
        result.append(StatusFact("wake", "接收与桥接", "Wake 限流", rate == nil ? .unknown : .observed,
            rate.map { "配置上限 \($0) 次 now／小时；本次是否限流未知" } ?? "未取得明确限流配置",
            "区分接收成功与唤醒许可", "限流时等待窗口；不自动提高权限或频率。", "wake_rate 按发送者与 agent 每小时计数；未读投递正文"))
        let bound = (bridge?["dispatcher_thread_id"] as? String).flatMap(UUID.init(uuidString:)) != nil
        result.append(StatusFact("bridge", "接收与桥接", "Helios 桥接与入口", bridge == nil ? .unknown : bound ? .observed : .mismatch,
            bridge == nil ? "未取得桥接配置" : bound ? "已配置合法入口标识；运行状态未知" : "配置缺少有效入口标识",
            "有效入口且实际接受投递", "入口绑定不证明在线；需原接收端验收。", "仅验证 UUID 形状，不显示会话标识"))
        let pending = bridgePending(home: home, configuredHome: bridge?["bridge_home"] as? String)
        result.append(StatusFact("bridge-queue", "接收与桥接", "桥接积压", pending == nil ? .unknown : pending! >= 10 ? .mismatch : .observed,
            pending.map { "数据库快照：待派发／重试／未确认共 \($0) 条" } ?? "未取得一致的只读数据库快照",
            "积压低于 10 条；计数不是任务完成证明", "有 WAL、超时或 schema 不匹配时保留未知；不触碰消息正文。", "固定 SQL COUNT；immutable 只读，无 WAL 时才采样"))
        result.append(StatusFact("bridge-lock", "接收与桥接", "桥接写锁", .unknown, "未探测锁持有者", "单个写入者实际持锁", "文件存在不等于锁被持有；不抢占锁做探测。", "未打开或修改 dispatch.lock"))
        let providers = json(".config/magpie/providers.json")
        let groups = providers?["groups"] as? [[String: Any]]
        let group = groups?.first { $0["id"] as? String == "subscription-fallback" }
        let members = group?["members"] as? [String]
        let labels = members?.prefix(8).map { value -> String in
            let lower = value.lowercased()
            if lower.contains("cursor") && lower.contains("grok") { return "Cursor Grok" }
            if lower.contains("gpt") { return "GPT" }
            if lower.contains("grok") { return "Grok" }
            return "其他配置项"
        }
        result.append(StatusFact("magpie", "模型与执行", "Magpie 兜底", providers == nil ? .unknown : group == nil || members == nil || members?.isEmpty == true ? .mismatch : .observed,
            labels.map { "配置顺序：" + $0.joined(separator: " → ") } ?? "未取得指定兜底组",
            "配置链路与预期一致，实际兜底另验", "此处仅展示配置；不推断正在使用哪条路由。", "仅固定组的公开模型类别；不读登录、密钥或用量文件"))
        let projection: [String: Any] = ["rate": rate ?? -1, "agentCount": agents?.count ?? -1,
            "codexConfigured": codex != nil, "entry": bridge?["dispatcher_thread_id"] as? String ?? "",
            "members": members ?? [], "routing": group?["routing"] as? String ?? "",
            "poll": bridge?["poll_seconds"] as? Double ?? -1,
            "replies": bridge?["allow_replies"] as? Bool ?? false]
        let data = (try? JSONSerialization.data(withJSONObject: projection, options: [.sortedKeys])) ?? Data()
        let revision = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        return (result, revision)
    }
    private static func bridgePending(home: URL, configuredHome: String?) -> Int? {
        let folder = home.appendingPathComponent(".tailmsg/codex-bridge")
        guard configuredHome == folder.path else { return nil }
        let url = folder.appendingPathComponent("bridge.sqlite3")
        var cursor = url
        while cursor.pathComponents.count > home.pathComponents.count {
            guard (try? cursor.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) != true else { return nil }
            cursor.deleteLastPathComponent()
        }
        guard let info = try? url.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]), info.isRegularFile == true,
              (info.fileSize ?? Int.max) <= 32 * 1024 * 1024,
              !FileManager.default.fileExists(atPath: url.path + "-wal") else { return nil }
        let before = SourceReader.revision(url)
        guard !FileManager.default.fileExists(atPath: url.path + "-journal") else { return nil }
        var db: OpaquePointer?
        guard sqlite3_open_v2(url.absoluteString + "?mode=ro&immutable=1", &db, SQLITE_OPEN_READONLY | SQLITE_OPEN_URI, nil) == SQLITE_OK else {
            if let db { sqlite3_close(db) }; return nil
        }
        defer { sqlite3_close(db) }
        sqlite3_busy_timeout(db, 50)
        sqlite3_progress_handler(db, 100_000, { _ in 1 }, nil)
        var statement: OpaquePointer?
        guard sqlite3_prepare_v2(db, "SELECT COUNT(*) FROM messages WHERE state IN ('pending','retry','uncertain')", -1, &statement, nil) == SQLITE_OK else { return nil }
        defer { sqlite3_finalize(statement) }
        guard sqlite3_step(statement) == SQLITE_ROW else { return nil }
        let count = Int(sqlite3_column_int64(statement, 0))
        guard before != nil, before == SourceReader.revision(url),
              !FileManager.default.fileExists(atPath: url.path + "-wal"),
              !FileManager.default.fileExists(atPath: url.path + "-journal") else { return nil }
        return count
    }

}
