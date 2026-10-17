import Foundation
import CryptoKit

/// Explicitly selected direct Bot transcript. Never opens the client's secrets or keychain.
/// Account scope comes from the selected cache key, not an assertion about the active login.
public enum BotCacheSource {
    public enum Failure: Error { case unsupported, unreadable, changedIdentity, incompleteRoster, concurrentWrite }
    static func decodeKey(_ text: String) -> String? {
        let alphabet = Array("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".utf8)
        var accumulator = 0, bits = 0, output: [UInt8] = []
        for byte in text.uppercased().utf8 where byte != 61 {
            guard let digit = alphabet.firstIndex(of: byte) else { return nil }
            accumulator = (accumulator << 5) | digit; bits += 5
            if bits >= 8 { bits -= 8; output.append(UInt8((accumulator >> bits) & 255)); accumulator &= (1 << bits) - 1 }
        }
        return String(bytes: output, encoding: .utf8)
    }
    static func encodeKey(_ text: String) -> String {
        let alphabet = Array("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567")
        var result = "", bits = 0, buffer = 0
        for byte in text.utf8 {
            buffer = (buffer << 8) | Int(byte); bits += 8
            while bits >= 5 { bits -= 5; result.append(alphabet[(buffer >> bits) & 31]); buffer &= (1 << bits) - 1 }
        }
        if bits > 0 { result.append(alphabet[(buffer << (5 - bits)) & 31]) }
        return result
    }
    static func accountKey(_ url: URL) throws -> String {
        guard url.pathExtension == "blob", let key = decodeKey(url.deletingPathExtension().lastPathComponent),
              key.hasPrefix("sand.client.slice.account.") else { throw Failure.unsupported }
        let account: String
        if let marker = key.range(of: ".transcript.replicas."), !key[marker.upperBound...].isEmpty {
            account = String(key[..<marker.lowerBound])
        } else if key.hasSuffix(".roster.last-roster") {
            account = String(key.dropLast(".roster.last-roster".count))
        } else { throw Failure.unsupported }
        guard account.count > "sand.client.slice.account.".count else { throw Failure.unsupported }
        return account
    }
    /// Filename-only account detection must include incomplete caches, without opening them.
    public static func contextScope(_ url: URL) throws -> String {
        let account = try accountKey(url)
        return "selected-cache:" + SHA256.hash(data: Data(account.utf8)).map { String(format: "%02x", $0) }.joined()
    }
    static func context(_ url: URL) throws -> (scope: String, bot: String, roster: URL) {
        guard let key = decodeKey(url.deletingPathExtension().lastPathComponent), key.hasPrefix("sand.client.slice.account."),
              let marker = key.range(of: ".transcript.replicas.") else { throw Failure.unsupported }
        let accountKey = String(key[..<marker.lowerBound])
        let bot = String(key[marker.upperBound...])
        guard !bot.isEmpty else { throw Failure.unsupported }
        let directory = url.deletingLastPathComponent()
        let rosterKey = accountKey + ".roster.last-roster"
        let namedRoster = directory.appendingPathComponent(encodeKey(rosterKey) + ".blob")
        let roster: URL
        if FileManager.default.fileExists(atPath: namedRoster.path) {
            roster = namedRoster
        } else {
            // Retain support for previously accepted noncanonical base32 names.
            // Normal selected caches need only their transcript and named roster;
            // fingerprinting must not enumerate and decode every other account file.
            let files = try FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil)
            guard let found = files.first(where: { $0.pathExtension == "blob" && decodeKey($0.deletingPathExtension().lastPathComponent) == rosterKey }) else { throw Failure.incompleteRoster }
            roster = found
        }
        return (try contextScope(url), bot, roster)
    }
    public static func fingerprint(_ url: URL) -> String {
        guard let context = try? context(url) else { return "unsupported:" + (SourceReader.revision(url) ?? "missing") }
        return [url, context.roster].map { SourceReader.revision($0) ?? "missing" }.joined(separator: "|")
    }
    private static func cacheData(_ url: URL) throws -> Data {
        let info = try url.resourceValues(forKeys: [.isSymbolicLinkKey, .isRegularFileKey])
        guard info.isRegularFile == true, info.isSymbolicLink != true else { throw Failure.unreadable }
        let handle = try FileHandle(forReadingFrom: url); defer { try? handle.close() }
        let data = try handle.read(upToCount: 8 * 1024 * 1024 + 1) ?? Data()
        guard data.count <= 8 * 1024 * 1024 else { throw Failure.unsupported }
        return data
    }
    static func value(_ url: URL) throws -> [String: Any] {
        guard let root = try JSONSerialization.jsonObject(with: cacheData(url)) as? [String: Any],
              let value = root["value"] as? [String: Any] else { throw Failure.unsupported }
        return value
    }
    public static func read(url: URL, expectedIdentity: AgentIdentity? = nil, allowMissingTranscript: Bool = false) throws -> CodexBatch {
        let context = try context(url)
        let identity = AgentIdentity(source: "grok-bot-cache", accountScope: context.scope, stableAgentID: context.bot)
        if let expectedIdentity, expectedIdentity != identity { throw Failure.changedIdentity }
        let before = fingerprint(url)
        let roster = try value(context.roster)
        guard let rows = roster["rows"] as? [[String: Any]], let botRow = rows.first(where: { $0["id"] as? String == context.bot && $0["isGroup"] as? Bool == false }) else { throw Failure.incompleteRoster }
        // Consume only explicit metadata from the already selected account roster.
        let groupID = botRow["groupId"] as? String
        let group = groupID.flatMap { id in rows.first { $0["id"] as? String == id && $0["isGroup"] as? Bool == true } }
        let department = (botRow["department"] as? String) ?? (group?["name"] as? String)
        if allowMissingTranscript, !FileManager.default.fileExists(atPath: url.path) {
            guard before == fingerprint(url) else { throw Failure.concurrentWrite }
            return CodexBatch(identity: identity, reports: [], displayName: (botRow["name"] as? String).map { String($0.prefix(120)) }, department: department.map { String($0.prefix(120)) })
        }
        var reports: [Report] = []
        var firstUser: String?
        var sawUser = false
        // Keep only the entry currently being interpreted alive. Validate the
        // whole bounded cache first, but never build ignored metadata objects.
        try JSONProjection.array(cacheData(url), at: ["value", "entries"]) { data in
            guard let entry = try JSONSerialization.jsonObject(with: data) as? [String: Any] else { throw Failure.unsupported }
            if !sawUser, entry["kind"] as? String == "message" {
                sawUser = true
                let message = entry["message"] as? [String: Any]
                if message?["type"] as? String == "text" { firstUser = RequirementContext.text(message?["content"]) }
            }
            guard entry["kind"] as? String == "send-message", entry["deliverTo"] == nil,
                  let message = entry["message"] as? [String: Any], message["type"] as? String == "text" else { return }
            if let author = entry["author"] as? [String: Any] {
                guard author["id"] as? String == context.bot else { return }
            } else {
                // Native direct replicas omit author. The selected conversation is a roster-verified
                // direct bot, and this delivered-message schema carries requestId + sequence.
                // User input is a different `message` record. Group replicas are never inferred.
                guard entry["author"] == nil, let request = entry["requestId"] as? String, !request.isEmpty,
                      entry["seq"] as? Int != nil else { return }
            }
            guard let id = entry["id"] as? String, !id.isEmpty, let stamp = entry["timestampMs"] as? NSNumber,
                  let text = message["content"] as? String, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { throw Failure.unsupported }
            let seconds = stamp.doubleValue / 1000
            guard seconds.isFinite, seconds > 0, seconds <= Date().timeIntervalSince1970 + 5 else { throw Failure.unsupported }
            var report = Report(nativeID: id, agent: identity, text: text, occurredAt: Date(timeIntervalSince1970: seconds), sourceStatus: "Bot 消息回报 · 任务状态未知")
            report.requirementContext = firstUser
            reports.append(report)
        }
        guard before == fingerprint(url) else { throw Failure.concurrentWrite }
        return CodexBatch(identity: identity, reports: reports.sorted { $0.occurredAt < $1.occurredAt }, displayName: (botRow["name"] as? String).map { String($0.prefix(120)) }, department: department.map { String($0.prefix(120)) })
    }
}
