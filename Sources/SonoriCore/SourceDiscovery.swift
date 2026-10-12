import Foundation

public enum SourceKind: String, CaseIterable, Codable, Sendable, Identifiable {
    case codex, antigravity, grok = "grok-bot-cache", cursor
    public var id: String { rawValue }
    public var title: String {
        switch self { case .codex: "Codex"; case .antigravity: "Antigravity CLI"; case .grok: "Grok Bot"; case .cursor: "Cursor" }
    }
}

public struct SourcePreferences: Codable, Equatable, Sendable {
    public var automaticDiscovery = false
    public var disabledSources: Set<SourceKind> = []
    /// A user-confirmed cache scope. Never switch it based on cache timestamps.
    public var grokScope: String?
    public init() {}
    public func isEnabled(_ kind: SourceKind) -> Bool { !disabledSources.contains(kind) }
}

public struct SourceCandidate: Identifiable, Hashable, Sendable {
    public let identity: AgentIdentity
    public let url: URL
    public let name: String
    public let modifiedAt: Date
    public var id: AgentIdentity { identity }
    public init(identity: AgentIdentity, url: URL, name: String, modifiedAt: Date) {
        self.identity = identity; self.url = url; self.name = name; self.modifiedAt = modifiedAt
    }
}

/// Explicit roots make discovery replayable without ever enumerating the user's real sources in tests.
public struct SourceRoots: Sendable {
    public let home: URL
    public let localScope: String
    public init(home: URL, localScope: String = "local:\(NSUserName())") { self.home = home.resolvingSymlinksInPath(); self.localScope = localScope }
    public func directory(_ kind: SourceKind) -> URL {
        let path = switch kind {
        case .codex: ".codex/sessions"
        case .antigravity: ".gemini/antigravity-cli/conversations"
        case .grok: "Library/Application Support/Grok Bot/sand-client-persistence"
        case .cursor: ".cursor/projects"
        }
        return home.appendingPathComponent(path)
    }
    public func scope(_ kind: SourceKind) -> String {
        localScope + (kind == .codex ? ":codex-rollout" : kind == .antigravity ? ":antigravity-cli" : ":cursor")
    }
}

public struct SourceDiscoveryResult: Sendable {
    public var candidates: [SourceCandidate] = []
    public var notices: [String] = []
    public init() {}
}

public enum SourceDiscovery {
    static func isDirectory(_ url: URL) -> Bool {
        guard let values = try? url.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey]) else { return false }
        return values.isDirectory == true && values.isSymbolicLink != true
    }
    public static func isRegularFile(_ url: URL) -> Bool {
        guard let values = try? url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey]) else { return false }
        return values.isRegularFile == true && values.isSymbolicLink != true
    }
    static func children(_ directory: URL) -> [URL] {
        guard !Task.isCancelled, isDirectory(directory) else { return [] }
        return (try? FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey])) ?? []
    }
    static func codexFiles(_ root: URL) -> [URL] {
        var directories = [root]
        var files: [URL] = []
        while !Task.isCancelled, let directory = directories.popLast() {
            for url in children(directory) where !url.lastPathComponent.hasPrefix(".") {
                if isDirectory(url) { directories.append(url) }
                else if url.pathExtension == "jsonl", isRegularFile(url) { files.append(url) }
            }
        }
        return files
    }
    static func codexSession(_ url: URL) throws -> String {
        // Discovery reads only the metadata record, never accepts report bodies.
        let handle = try FileHandle(forReadingFrom: url); defer { try? handle.close() }
        let data = try handle.read(upToCount: 64 * 1024) ?? Data()
        guard let end = data.firstIndex(of: 10),
              let row = try JSONSerialization.jsonObject(with: data[..<end]) as? [String: Any], row["type"] as? String == "session_meta",
              let payload = row["payload"] as? [String: Any], let id = payload["id"] as? String, !id.isEmpty else { throw CodexSourceFailure.missingIdentity }
        return id
    }
    public static func scan(roots: SourceRoots, preferences: SourcePreferences) -> SourceDiscoveryResult {
        var result = SourceDiscoveryResult()
        guard preferences.automaticDiscovery else { return result }
        for kind in SourceKind.allCases where preferences.isEnabled(kind) {
            guard !Task.isCancelled else { return SourceDiscoveryResult() }
            let directory = roots.directory(kind)
            var parent = directory
            var linked = false
            while parent.pathComponents.count > roots.home.pathComponents.count {
                if (try? parent.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == true { linked = true; break }
                parent.deleteLastPathComponent()
            }
            guard !linked else {
                result.notices.append("\(kind.title)：来源目录含符号链接，请使用明确的手动接入。")
                continue
            }
            var files: [URL]
            switch kind {
            case .codex: files = codexFiles(directory)
            case .antigravity: files = children(directory).filter { $0.pathExtension == "db" }
            case .grok: files = children(directory).filter { $0.pathExtension == "blob" }
            case .cursor:
                // Deliberately enumerate this exact shape; never recurse into chats, hooks or IDE databases.
                files = children(directory).filter(isDirectory).flatMap { workspace in
                    children(workspace.appendingPathComponent("agent-transcripts")).filter(isDirectory).flatMap { children($0) }
                }.filter { $0.pathExtension == "jsonl" }
            }
            files = files.filter(isRegularFile)
            var grokScope = preferences.grokScope
            if kind == .grok {
                let scopes = Set(files.compactMap { try? BotCacheSource.context($0).scope })
                if grokScope == nil, scopes.count == 1 { grokScope = scopes.first }
                if grokScope == nil, !scopes.isEmpty {
                    result.notices.append("Grok 缓存含多个账号，无法确认当前账号。请在高级中选择一个直接会话，确认并固定账号范围。")
                    continue
                }
            }
            var skipped = 0
            for url in files {
                guard !Task.isCancelled else { return SourceDiscoveryResult() }
                do {
                    let identity: AgentIdentity
                    let name: String
                    switch kind {
                    case .codex:
                        identity = AgentIdentity(source: kind.rawValue, accountScope: roots.scope(kind), stableAgentID: try codexSession(url))
                        name = "Codex · \(identity.stableAgentID)"
                    case .antigravity:
                        let session = url.deletingPathExtension().lastPathComponent
                        guard UUID(uuidString: session) != nil else { continue }
                        identity = AgentIdentity(source: kind.rawValue, accountScope: roots.scope(kind), stableAgentID: session)
                        name = "Antigravity · \(session)"
                    case .grok:
                        guard let context = try? BotCacheSource.context(url), context.scope == grokScope else { continue }
                        let roster = try BotCacheSource.value(context.roster)
                        guard let rows = roster["rows"] as? [[String: Any]], let row = rows.first(where: { $0["id"] as? String == context.bot && $0["isGroup"] as? Bool == false }) else { continue }
                        identity = AgentIdentity(source: kind.rawValue, accountScope: context.scope, stableAgentID: context.bot)
                        name = String((row["name"] as? String ?? context.bot).prefix(120))
                    case .cursor:
                        identity = try CursorSource.identity(url: url, scope: roots.scope(kind))
                        name = "Cursor · \(identity.stableAgentID)"
                    }
                    let modified = try url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate ?? .distantPast
                    result.candidates.append(SourceCandidate(identity: identity, url: url, name: name, modifiedAt: modified))
                } catch { skipped += 1 }
            }
            if skipped > 0 { result.notices.append("\(kind.title)：\(skipped) 个文件暂不可识别，未接入。") }
        }
        // Newest files first. Rotations of one stable identity remain a single candidate.
        var seen: Set<AgentIdentity> = []
        result.candidates = result.candidates.sorted { $0.modifiedAt == $1.modifiedAt ? $0.url.path < $1.url.path : $0.modifiedAt > $1.modifiedAt }.filter { seen.insert($0.identity).inserted }
        return result
    }
}
