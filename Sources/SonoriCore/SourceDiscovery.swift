import Foundation

public enum SourceKind: String, CaseIterable, Codable, Sendable, Identifiable {
    case codex, antigravity, grok = "grok-bot-cache", cursor, grokBuild = "grok-build"
    public var isShortLived: Bool { self != .grok }
    /// Platforms that shipped before the opt-in rule (2026-10-13). They stay enabled unless the
    /// user turned them off. Every platform added later is off until the user enables it, and
    /// migration never turns one on. Do not add new kinds to this list.
    public static let legacy: Set<SourceKind> = [.codex, .antigravity, .grok, .cursor]
    public var requiresOptIn: Bool { !Self.legacy.contains(self) }
    public var id: String { rawValue }
    public var title: String {
        switch self { case .codex: "Codex"; case .antigravity: "Antigravity CLI"; case .grok: "Grok Bot"; case .cursor: "Cursor"; case .grokBuild: "Grok Build" }
    }
}

public struct SourcePreferences: Codable, Equatable, Sendable {
    /// Platform keys include SourceKind.rawValue and "yobiru". Absent entries inherit globally.
    public var defaults: [String: PlatformDefaults]?
    public var hookDisabledSources: Set<String>?
    public var hookEnabledSources: Set<String>?
    public static let optInHooks: Set<String> = ["zcode", "deepseek-harness", "claude-code"]
    public static let hookSources: Set<String> = ["opencode", "zcode", "deepseek-harness", "claude-code"]
    public func hookIsEnabled(_ source: String) -> Bool {
        Self.hookSources.contains(source) && !(hookDisabledSources ?? []).contains(source)
            && (!Self.optInHooks.contains(source) || hookEnabledSources?.contains(source) == true)
    }
    public mutating func setHookEnabled(_ source: String, _ enabled: Bool) {
        var disabled = hookDisabledSources ?? []
        var opted = hookEnabledSources ?? []
        if enabled { disabled.remove(source); opted.insert(source) }
        else { disabled.insert(source); opted.remove(source) }
        hookDisabledSources = disabled; hookEnabledSources = opted
    }
    /// Absent in older inboxes: Yobiru remains enabled.
    public var yobiruEnabled: Bool?
    /// Missing entries enable automatic reception for short-lived platforms only.
    public var autoReceive: [String: Bool]?
    /// Explicitly disconnected identities stay disconnected until manually reattached.
    public var disconnectedSessions: [AgentIdentity]?
    public func automaticallyReceives(_ kind: SourceKind) -> Bool {
        kind.isShortLived && (autoReceive?[kind.rawValue] ?? true)
    }
    public var needsDiscovery: Bool {
        automaticDiscovery || SourceKind.allCases.contains { isEnabled($0) && automaticallyReceives($0) }
    }
    public var automaticDiscovery = false
    public var disabledSources: Set<SourceKind> = []
    /// Opt-in platforms the user explicitly enabled. Optional so older inboxes decode; absent = none.
    public var enabledSources: Set<SourceKind>?
    /// A user-confirmed cache scope. Never switch it based on cache timestamps.
    public var grokScope: String?
    public init() {}
    public func isEnabled(_ kind: SourceKind) -> Bool {
        !disabledSources.contains(kind) && (!kind.requiresOptIn || enabledSources?.contains(kind) == true)
    }
    /// The platform master switch for any platform: file kinds, Yobiru and hook-only platforms.
    /// A platform without a switch is on; readers and the hook decoder only produce known ones.
    public func isEnabled(platform: String) -> Bool {
        if let kind = SourceKind(rawValue: platform) { return isEnabled(kind) }
        if platform == "yobiru" { return yobiruEnabled != false }
        return !Self.hookSources.contains(platform) || hookIsEnabled(platform)
    }
    /// The platform-level master switch; above automatic reception.
    public mutating func setEnabled(_ kind: SourceKind, _ enabled: Bool) {
        if enabled { disabledSources.remove(kind) } else { disabledSources.insert(kind) }
        if kind.requiresOptIn {
            var opted = enabledSources ?? []
            if enabled { opted.insert(kind) } else { opted.remove(kind) }
            enabledSources = opted
        }
    }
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
        case .grokBuild: ".grok/sessions"
        }
        return home.appendingPathComponent(path)
    }
    /// Codex moves finished rollouts from `sessions/YYYY/MM/DD/` into a flat `archived_sessions/`
    /// keeping the file name. Returns the archived copy of a vanished transcript, if any.
    public func archivedCodexTranscript(for path: String) -> URL? {
        let name = URL(fileURLWithPath: path).lastPathComponent
        guard name.hasSuffix(".jsonl"), !name.hasPrefix(".") else { return nil }
        let url = home.appendingPathComponent(".codex/archived_sessions").appendingPathComponent(name)
        return url.path != path && SourceDiscovery.isRegularFile(url) ? url : nil
    }
    public func scope(_ kind: SourceKind) -> String {
        switch kind {
        case .codex: localScope + ":codex-rollout"
        case .antigravity: localScope + ":antigravity-cli"
        case .cursor: localScope + ":cursor"
        case .grokBuild: localScope + ":grok-build"
        case .grok: localScope + ":grok-bot-cache" // Real Grok identities use selected-cache scope from cache keys.
        }
    }
}

public struct SourceDiscoveryResult: Sendable {
    public var candidates: [SourceCandidate] = []
    public var notices: [String] = []
    public init() {}
}

/// Codex session ids of the transcripts the latest scan listed. A fixed-size FIFO cache
/// hit nothing once the scan, which walks the same files in the same order every minute,
/// listed more files than it held: every scan then re-read every header. Here each scan
/// keeps exactly the files it listed, so the index is bounded by the transcripts on disk
/// (a few hundred bytes each) and an unchanged file is never reopened.
final class CodexSessionIndex: @unchecked Sendable {
    private let lock = NSLock()
    private var entries: [String: (inode: UInt64, id: String)] = [:]
    func id(path: String, inode: UInt64) -> String? {
        lock.withLock { entries[path].flatMap { $0.inode == inode ? $0.id : nil } }
    }
    func record(_ id: String, path: String, inode: UInt64) {
        lock.withLock { entries[path] = (inode, id) }
    }
    /// Drops files the scan no longer lists (archived, deleted).
    func retain(paths: Set<String>) {
        lock.withLock { entries = entries.filter { paths.contains($0.key) } }
    }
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
        // Prefetch every key the scan asks each child for, so classification and the
        // candidate's modification time cost no further stat per file.
        return (try? FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey, .isRegularFileKey, .contentModificationDateKey])) ?? []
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
    /// A transcript's first record never changes, so its session id is kept per file
    /// (path + inode); every scan used to reopen and decode every transcript header.
    private static let sessionIndex = CodexSessionIndex()
    static func codexSession(_ url: URL) throws -> String {
        let inode = ((try? FileManager.default.attributesOfItem(atPath: url.path))?[.systemFileNumber] as? NSNumber)?.uint64Value
        if let inode, let cached = sessionIndex.id(path: url.path, inode: inode) { return cached }
        let id = try readCodexSession(url)
        if let inode { sessionIndex.record(id, path: url.path, inode: inode) }
        return id
    }
    static func readCodexSession(_ url: URL) throws -> String {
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
        for kind in SourceKind.allCases where preferences.isEnabled(kind) && (preferences.automaticDiscovery || preferences.automaticallyReceives(kind)) {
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
            case .grokBuild:
                // Exactly sessions/<workspace>/<session>/chat_history.jsonl; never the search DB or auth.
                files = children(directory).filter(isDirectory).flatMap { workspace in
                    children(workspace).filter(isDirectory).map { $0.appendingPathComponent(GrokBuildSource.transcriptName) }
                }
            }
            files = files.filter(isRegularFile)
            var grokScope = preferences.grokScope
            if kind == .grok {
                let scopes = Set(files.compactMap { try? BotCacheSource.contextScope($0) })
                if grokScope == nil, scopes.count == 1 { grokScope = scopes.first }
                if grokScope == nil, !scopes.isEmpty {
                    result.notices.append("Grok 缓存含多个账号，无法确认当前账号。请在高级中选择一个直接会话，确认并固定账号范围。")
                    continue
                }
            }
            if kind == .grok {
                for rosterURL in files {
                    guard !Task.isCancelled else { return SourceDiscoveryResult() }
                    guard let account = try? BotCacheSource.accountKey(rosterURL),
                          BotCacheSource.decodeKey(rosterURL.deletingPathExtension().lastPathComponent) == account + ".roster.last-roster",
                          let scope = try? BotCacheSource.contextScope(rosterURL), scope == grokScope else { continue }
                    do {
                        let roster = try BotCacheSource.value(rosterURL)
                        guard let rows = roster["rows"] as? [[String: Any]] else { continue }
                        for row in rows where row["isGroup"] as? Bool == false {
                            guard !Task.isCancelled else { return SourceDiscoveryResult() }
                            guard let bot = row["id"] as? String, !bot.isEmpty else { continue }
                            let key = account + ".transcript.replicas." + bot
                            // Preserve the cache's actual filename spelling/padding when it exists.
                            let url = files.first { BotCacheSource.decodeKey($0.deletingPathExtension().lastPathComponent) == key }
                                ?? directory.appendingPathComponent(BotCacheSource.encodeKey(key) + ".blob")
                            let modified = (try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
                            result.candidates.append(SourceCandidate(identity: AgentIdentity(source: kind.rawValue, accountScope: scope, stableAgentID: bot), url: url,
                                name: String((row["name"] as? String ?? bot).prefix(120)), modifiedAt: modified))
                        }
                    } catch { result.notices.append("Grok：固定账号的名册暂不可读，未接入。") }
                }
                continue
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
                    case .grok: continue // Roster candidates are handled above, including absent transcripts.
                    case .cursor:
                        identity = try CursorSource.identity(url: url, scope: roots.scope(kind))
                        name = "Cursor · \(identity.stableAgentID)"
                    case .grokBuild:
                        identity = try GrokBuildSource.identity(url: url, scope: roots.scope(kind))
                        name = GrokBuildSource.displayName(session: url.deletingLastPathComponent()).map { "Grok Build · \($0)" } ?? "Grok Build · \(identity.stableAgentID)"
                    }
                    let modified = try url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate ?? .distantPast
                    result.candidates.append(SourceCandidate(identity: identity, url: url, name: name, modifiedAt: modified))
                } catch { skipped += 1 }
            }
            if skipped > 0 { result.notices.append("\(kind.title)：\(skipped) 个文件暂不可识别，未接入。") }
            if kind == .codex { sessionIndex.retain(paths: Set(files.map(\.path))) }
        }
        // Newest files first. Rotations of one stable identity remain a single candidate.
        var seen: Set<AgentIdentity> = []
        result.candidates = result.candidates.sorted { $0.modifiedAt == $1.modifiedAt ? $0.url.path < $1.url.path : $0.modifiedAt > $1.modifiedAt }.filter { seen.insert($0.identity).inserted }
        return result
    }
}
