import Foundation
import CryptoKit

public enum StatusConfigReader {
    /// Fixed allowlist, bounded reads; never read Codex sessions.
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
        let projection: [String: Any] = ["members": members ?? [], "routing": group?["routing"] as? String ?? ""]
        let data = (try? JSONSerialization.data(withJSONObject: projection, options: [.sortedKeys])) ?? Data()
        let revision = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        return (result, revision)
    }
}
