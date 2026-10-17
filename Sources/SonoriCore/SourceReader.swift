import Foundation

public enum SourceReader {
    // Polling runs on long-lived executors. Release Foundation decoding and file
    // metadata temporaries after each synchronous read, before the next source.
    public static func readSelected(_ url: URL, source: String, roots: SourceRoots, expectedIdentity: AgentIdentity? = nil, now: Date = .now, allowedGrokScope: String? = nil) throws -> CodexBatch {
        return try autoreleasepool {
            guard SourceDiscovery.isRegularFile(url) || (source == "grok-bot-cache" && expectedIdentity != nil && !FileManager.default.fileExists(atPath: url.path)) else { throw CodexSourceFailure.malformed }
            switch source {
            case "yobiru": return try YobiruSource.read(url: url)
            case "grok-bot-cache":
                if let allowedGrokScope, try BotCacheSource.contextScope(url) != allowedGrokScope { throw BotCacheSource.Failure.changedIdentity }
                return try BotCacheSource.read(url: url, expectedIdentity: expectedIdentity, allowMissingTranscript: expectedIdentity != nil)
            case "antigravity": return try AntigravitySource.read(database: url, scope: roots.scope(.antigravity), expectedSession: expectedIdentity?.stableAgentID)
            case "cursor": return try CursorSource.read(url: url, scope: roots.scope(.cursor), expectedIdentity: expectedIdentity, now: now)
            case "codex": return try CodexSource.read(url: url, scope: roots.scope(.codex), expectedSession: expectedIdentity?.stableAgentID)
            case "grok-build": return try GrokBuildSource.read(url: url, scope: roots.scope(.grokBuild), expectedIdentity: expectedIdentity)
            default: throw CodexSourceFailure.malformed
            }
        }
    }
    public static func revision(_ url: URL) -> String? {
        guard let value = try? url.resourceValues(forKeys: [.fileSizeKey, .contentModificationDateKey, .fileResourceIdentifierKey]) else { return nil }
        return "\(value.fileSize ?? -1):\(value.contentModificationDate?.timeIntervalSince1970 ?? 0):\(String(describing: value.fileResourceIdentifier))"
    }
    public static func fingerprint(_ connection: SourceConnection) -> String {
        return autoreleasepool {
            let url = URL(fileURLWithPath: connection.path)
            if connection.kind == "yobiru" { return YobiruSource.fingerprint(url) }
            if connection.kind == "grok-bot-cache" { return BotCacheSource.fingerprint(url) }
            let paths: [URL]
            if connection.kind == "antigravity" {
                let root = url.deletingLastPathComponent().deletingLastPathComponent()
                let summary = root.appendingPathComponent("conversation_summaries.db")
                paths = [url, URL(fileURLWithPath: url.path + "-wal"), summary, URL(fileURLWithPath: summary.path + "-wal"),
                         root.appendingPathComponent("brain/\(connection.sessionID)/.system_generated/logs/transcript_full.jsonl")]
            } else { paths = [url] }
            return paths.map { revision($0) ?? "missing" }.joined(separator: "|")
        }
    }
    public static func read(_ connection: SourceConnection, now: Date = .now) throws -> CodexBatch {
        return try autoreleasepool {
            switch connection.kind {
            case "cursor":
                let url = URL(fileURLWithPath: connection.path)
                let workspace = url.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().lastPathComponent
                guard connection.scope.hasSuffix(":" + workspace) else { throw CursorSource.Failure.changedIdentity }
                return try CursorSource.read(url: url, scope: String(connection.scope.dropLast(workspace.count + 1)), expectedIdentity: AgentIdentity(source: "cursor", accountScope: connection.scope, stableAgentID: connection.sessionID), now: now)
            case "yobiru": return try YobiruSource.read(url: URL(fileURLWithPath: connection.path), expectedIdentity: AgentIdentity(source: "yobiru", accountScope: connection.scope, stableAgentID: connection.sessionID))
            case "codex": return try CodexSource.read(url: URL(fileURLWithPath: connection.path), scope: connection.scope, expectedSession: connection.sessionID)
            case "grok-bot-cache": return try BotCacheSource.read(url: URL(fileURLWithPath: connection.path), expectedIdentity: AgentIdentity(source: connection.kind, accountScope: connection.scope, stableAgentID: connection.sessionID))
            case "antigravity": return try AntigravitySource.read(database: URL(fileURLWithPath: connection.path), scope: connection.scope, expectedSession: connection.sessionID)
            case "grok-build":
                let url = URL(fileURLWithPath: connection.path)
                let workspace = url.deletingLastPathComponent().deletingLastPathComponent().lastPathComponent
                guard connection.scope.hasSuffix(":" + workspace) else { throw GrokBuildSource.Failure.changedIdentity }
                return try GrokBuildSource.read(url: url, scope: String(connection.scope.dropLast(workspace.count + 1)), expectedIdentity: connection.identityValue)
            default: throw AntigravitySource.Failure.unsupported
            }
        }
    }
}

extension SourceConnection {
    var identityValue: AgentIdentity { AgentIdentity(source: kind, accountScope: scope, stableAgentID: sessionID) }
}
