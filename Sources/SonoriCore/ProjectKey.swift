import Foundation

/// The project a session works in, derived from its working directory by reading files only
/// (no `git` process). Worktrees fold into their main repository; clones of one remote share a key.
public struct ProjectKey: Equatable, Sendable {
    public let key: String
    public let name: String

    private static let cache = BoundedCache<String, ProjectKey>(capacity: 256)

    public static func resolve(_ cwd: String) -> ProjectKey? {
        guard cwd.hasPrefix("/") else { return nil }
        if let cached = cache.value(for: cwd) { return cached }
        let start = URL(fileURLWithPath: cwd).standardizedFileURL.resolvingSymlinksInPath()
        let resolved = repository(containing: start).map { root, commonDir in
            if let remote = originURL(commonDir: commonDir).flatMap(normalizedRemote) {
                return ProjectKey(key: "remote:" + remote, name: remote.split(separator: "/").last.map(String.init) ?? root.lastPathComponent)
            }
            return ProjectKey(key: "path:" + root.path, name: root.lastPathComponent)
        } ?? ProjectKey(key: "path:" + start.path, name: start.path == "/" ? "/" : start.lastPathComponent)
        cache.insert(resolved, for: cwd)
        return resolved
    }

    /// The main checkout's root and its shared git directory, walking up from `start`.
    static func repository(containing start: URL) -> (root: URL, commonDir: URL)? {
        var directory = start
        while true {
            let dotGit = directory.appendingPathComponent(".git")
            var isDirectory: ObjCBool = false
            if FileManager.default.fileExists(atPath: dotGit.path, isDirectory: &isDirectory) {
                if isDirectory.boolValue { return (directory, dotGit) }
                // A linked worktree: `.git` is a file pointing at `<main>/.git/worktrees/<name>`.
                if let gitDir = pointer(in: dotGit, prefix: "gitdir:", relativeTo: directory) {
                    let common = pointer(in: gitDir.appendingPathComponent("commondir"), prefix: nil, relativeTo: gitDir) ?? gitDir
                    let root = common.lastPathComponent == ".git" ? common.deletingLastPathComponent() : directory
                    return (root.standardizedFileURL, common)
                }
                return (directory, dotGit)
            }
            let parent = directory.deletingLastPathComponent()
            if parent.path == directory.path { return nil }
            directory = parent
        }
    }

    private static func pointer(in file: URL, prefix: String?, relativeTo base: URL) -> URL? {
        guard let data = try? Data(contentsOf: file, options: .uncached), data.count <= 4096,
              var text = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) else { return nil }
        if let prefix {
            guard text.hasPrefix(prefix) else { return nil }
            text = text.dropFirst(prefix.count).trimmingCharacters(in: .whitespaces)
        }
        guard !text.isEmpty else { return nil }
        let url = text.hasPrefix("/") ? URL(fileURLWithPath: text) : base.appendingPathComponent(text)
        return url.standardizedFileURL
    }

    /// `url` of `[remote "origin"]` in the shared git config.
    static func originURL(commonDir: URL) -> String? {
        guard let data = try? Data(contentsOf: commonDir.appendingPathComponent("config"), options: .uncached),
              data.count <= 256 * 1024, let text = String(data: data, encoding: .utf8) else { return nil }
        var inOrigin = false
        for raw in text.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line.hasPrefix("[") {
                inOrigin = line.replacingOccurrences(of: " ", with: "") == "[remote\"origin\"]"
                continue
            }
            guard inOrigin, let equals = line.firstIndex(of: "="),
                  line[..<equals].trimmingCharacters(in: .whitespaces) == "url" else { continue }
            let value = line[line.index(after: equals)...].trimmingCharacters(in: .whitespaces)
            return value.isEmpty ? nil : value
        }
        return nil
    }

    /// `git@github.com:o/r.git`, `https://user@github.com/o/r` and `ssh://git@github.com/o/r.git`
    /// all become `github.com/o/r`. Local paths stay paths.
    static func normalizedRemote(_ remote: String) -> String? {
        var value = remote.trimmingCharacters(in: .whitespaces)
        if let scheme = value.range(of: "://") { value = String(value[scheme.upperBound...]) }
        else if !value.hasPrefix("/"), let colon = value.firstIndex(of: ":"), !value[..<colon].contains("/") {
            value = value[..<colon] + "/" + value[value.index(after: colon)...]
        }
        if !value.hasPrefix("/"), let slash = value.firstIndex(of: "/"), let at = value[..<slash].lastIndex(of: "@") {
            value = String(value[value.index(after: at)...])
        }
        while value.hasSuffix("/") { value.removeLast() }
        if value.hasSuffix(".git") { value.removeLast(4) }
        guard !value.isEmpty else { return nil }
        if let slash = value.firstIndex(of: "/"), !value.hasPrefix("/") {
            value = value[..<slash].lowercased() + value[slash...]
        }
        return value
    }
}
