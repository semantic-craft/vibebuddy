import Foundation

/// Grok Bot (`/Applications/Grok Bot.app`, `com.anysphere.sand`) has no local hooks: its bots
/// run in the cloud, and the desktop client mirrors each conversation into one JSON blob under
/// `sand-client-persistence`, named by the base32 of `sand.client.slice.account.<account>.…`.
/// Sonori watches that one folder (`GrokBotWatcher`), and `GrokBotFeed` turns what a bot wrote
/// after watching began into turn starts and finished replies. Only direct bots on the account's
/// roster speak; group conversations do not. Nothing here is written to disk.
public enum GrokBotCache {
    public static let source = "grok-bot"
    public static let maximumBytes = 8 * 1024 * 1024
    public static func directory(home: URL) -> URL {
        home.appendingPathComponent("Library/Application Support/Grok Bot/sand-client-persistence", isDirectory: true)
    }

    public enum Blob: Equatable, Sendable {
        case transcript(account: String, bot: String)
        case roster(account: String)
    }
    static let keyPrefix = "sand.client.slice.account."
    static let transcriptMarker = ".transcript.replicas."
    static let rosterSuffix = ".roster.last-roster"

    /// What a cache file holds, from its name alone; nil for every other slice.
    public static func classify(_ filename: String) -> Blob? {
        guard filename.hasSuffix(".blob"), let key = decodeKey(String(filename.dropLast(5))), key.hasPrefix(keyPrefix) else { return nil }
        if let marker = key.range(of: transcriptMarker) {
            let account = String(key[..<marker.lowerBound]), bot = String(key[marker.upperBound...])
            guard account.count > keyPrefix.count, !bot.isEmpty else { return nil }
            return .transcript(account: account, bot: bot)
        }
        guard key.hasSuffix(rosterSuffix), key.count > keyPrefix.count + rosterSuffix.count else { return nil }
        return .roster(account: String(key.dropLast(rosterSuffix.count)))
    }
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
        return result.lowercased()
    }
    /// The cache file name for `blob`; fixtures write these.
    public static func filename(_ blob: Blob) -> String {
        switch blob {
        case .transcript(let account, let bot): encodeKey(account + transcriptMarker + bot) + ".blob"
        case .roster(let account): encodeKey(account + rosterSuffix) + ".blob"
        }
    }

    static func value(_ data: Data) -> [String: Any]? {
        guard data.count <= maximumBytes, let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
        return root["value"] as? [String: Any]
    }
    /// Direct bots on the roster, id → name. Groups are left out.
    public static func directBots(_ data: Data) -> [String: String] {
        guard let rows = value(data)?["rows"] as? [[String: Any]] else { return [:] }
        var bots: [String: String] = [:]
        for row in rows where row["isGroup"] as? Bool == false {
            guard let id = row["id"] as? String, !id.isEmpty else { continue }
            bots[id] = (row["name"] as? String).map { String($0.prefix(120)) } ?? ""
        }
        return bots
    }

    public struct Entry: Equatable, Sendable {
        public var id: String
        public var seq: Int
        public var phase: TurnPhase
        /// The bot's reply; for a start, the user's prompt.
        public var text: String
        public var occurredAt: Date
    }
    /// The user's own prompts (starts) and the bot's text replies (finishes), in file order.
    /// Messages relayed from other bots, widgets, events and still-streaming input are skipped.
    public static func entries(_ data: Data, bot: String) -> [Entry]? {
        guard let rows = value(data)?["entries"] as? [[String: Any]] else { return nil }
        return rows.compactMap { row in
            guard let id = row["id"] as? String, !id.isEmpty, let seq = row["seq"] as? Int,
                  let stamp = row["timestampMs"] as? NSNumber, stamp.doubleValue > 0 else { return nil }
            let date = Date(timeIntervalSince1970: stamp.doubleValue / 1000)
            switch row["kind"] as? String {
            case "message":
                guard row["role"] as? String == "user", row["fromAgent"] == nil, row["isStreaming"] as? Bool != true,
                      let text = RequirementContext.text(row["content"]) else { return nil }
                return Entry(id: id, seq: seq, phase: .started, text: text, occurredAt: date)
            case "send-message":
                guard row["deliverTo"] == nil, row["author"] == nil || (row["author"] as? [String: Any])?["id"] as? String == bot,
                      let message = row["message"] as? [String: Any], message["type"] as? String == "text",
                      let text = message["content"] as? String, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                      text.utf8.count <= 256 * 1024 else { return nil }
                return Entry(id: id, seq: seq, phase: .finished, text: text, occurredAt: date)
            default: return nil
            }
        }
    }
}

/// Which Grok Bot entries are new, kept in memory only. Entries dated before `since` (the
/// moment watching began) are never spoken, so turning the platform on or relaunching Sonori
/// does not read out old conversations; after that, each bot's highest sequence seen marks
/// what has been handed over. Re-reads of an unchanged file yield nothing.
public struct GrokBotFeed: Sendable {
    public let since: Date
    private var lastSeq: [String: Int] = [:]
    public init(since: Date) { self.since = since }

    /// New starts and replies of direct bot `bot` (named `name` on the roster), oldest first.
    public mutating func completions(bot: String, name: String, data: Data) -> [HookCompletion] {
        guard let entries = GrokBotCache.entries(data, bot: bot) else { return [] }
        let floor = lastSeq[bot] ?? Int.min
        if let top = entries.map(\.seq).max() { lastSeq[bot] = max(floor, top) }
        let speaker = ProjectKey(key: "bot:" + bot, name: name.isEmpty ? String(bot.prefix(8)) : name)
        var prompt: String?
        var result: [HookCompletion] = []
        for entry in entries {
            if entry.phase == .started { prompt = entry.text }
            guard entry.seq > floor, entry.occurredAt >= since else { continue }
            let started = entry.phase == .started
            var completion = HookCompletion(source: GrokBotCache.source, session: bot, nativeID: (started ? "start:" : "bot:") + entry.id,
                                            text: started ? "" : entry.text, context: prompt.map { String($0.prefix(16_384)) },
                                            occurredAt: entry.occurredAt, workspace: nil)
            completion.phase = entry.phase
            completion.speaker = speaker
            result.append(completion)
        }
        return result
    }
}
