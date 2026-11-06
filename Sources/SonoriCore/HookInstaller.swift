import CryptoKit
import Foundation

/// Claude Code (CLI and the desktop app's Code tab) reports through a user-level `Stop` hook.
/// The documented Stop payload carries `session_id` and `last_assistant_message` but no turn ID,
/// so a turn is keyed by the prompt (when present) and the final text: a retried delivery
/// collapses, a later turn in the same session does not.
public enum ClaudeCodeHook {
    public static let source = "claude-code"

    static func turnID(_ payload: [String: Any], text: String) -> String {
        let prompt = payload["prompt_id"] as? String ?? ""
        let digest = SHA256.hash(data: Data((prompt + "\u{0}" + text).utf8))
        return digest.map { String(format: "%02x", $0) }.joined()
    }
}

/// Codex (CLI and the macOS app) runs Claude-style hooks from `~/.codex/hooks.json`; its `Stop`
/// payload carries `session_id`, `turn_id`, `last_assistant_message` and `cwd`. Antigravity's
/// hooks are described in `AntigravityHook`.
public enum CodexHook {
    public static let source = "codex"
}

public enum HookInstallFailure: Error, Equatable { case unreadableSettings, symlink, changedConcurrently, unsupportedPlatform, switchedOff }

/// Edits only Sonori's own entries in the agent's hook file and keeps every other key and hook.
/// Three layouts: Claude Code and Codex (`~/.claude/settings.json`, `~/.codex/hooks.json`) nest
/// `hooks → event → [{hooks: [entry]}]`, one entry under `UserPromptSubmit` (the turn's start)
/// and one under `Stop` (its end); Antigravity (`~/.gemini/config/hooks.json`) maps a hook name
/// to `event → [entry]`, so Sonori owns one named group, `sonori`, with `PreInvocation` and
/// `Stop`; ZCode (`~/.zcode/cli/config.json`) nests one more level, `hooks → enabled + events →
/// event → [{hooks: [entry]}]`, and runs nothing while `hooks.enabled` is false, so installing
/// turns that switch on unless the user switched it off explicitly. The entries match
/// `scripts/sonori-hooks.py`, so either installer recognises them.
public struct HookInstaller {
    public let home: URL
    public let platform: String
    public let grokHome: URL
    /// The events Sonori listens to, in the hook file's key order.
    public static let events = ["UserPromptSubmit", "Stop"]
    /// Antigravity's own named group in its hook file.
    static let antigravityGroup = "sonori"
    /// nil for platforms received through file monitoring or a local status subscription.
    public static func hookFile(for platform: String) -> String? {
        switch platform {
        case ClaudeCodeHook.source: ".claude/settings.json"
        case CodexHook.source: ".codex/hooks.json"
        case AntigravityHook.source: ".gemini/config/hooks.json"
        case GrokBuildHook.source: ".grok/hooks/sonori.json"
        case ZCodeHook.source: ".zcode/cli/config.json"
        default: nil
        }
    }
    public init(home: URL, platform: String, grokHome: URL? = nil) throws {
        guard Self.hookFile(for: platform) != nil else { throw HookInstallFailure.unsupportedPlatform }
        self.home = home; self.platform = platform
        self.grokHome = grokHome ?? home.appendingPathComponent(".grok")
    }
    private var named: Bool { platform == AntigravityHook.source }
    /// ZCode keeps its events one level deeper (`hooks.events`) behind an `enabled` switch.
    private var nestedEvents: Bool { platform == ZCodeHook.source }
    /// This platform's events, in the hook file's key order.
    public var events: [String] { named ? AntigravityHook.events : Self.events }
    public var settings: URL {
        platform == GrokBuildHook.source ? grokHome.appendingPathComponent("hooks/sonori.json") : home.appendingPathComponent(Self.hookFile(for: platform)!)
    }
    public var script: URL { home.appendingPathComponent("Library/Application Support/Sonori/bin/sonori-hook.sh") }
    public var command: String { "'" + script.path.replacingOccurrences(of: "'", with: "'\"'\"'") + "' " + platform }
    /// Antigravity's payload names no event, so the forwarder is told it as a second argument.
    func command(for event: String) -> String { named ? command + " " + event : command }
    func entry(for event: String) -> [String: Any] {
        if named { return ["type": "command", "command": command(for: event), "timeout": 10] }
        // ZCode runs the forwarder without a shell; `timeoutMs` is its only timeout field.
        if nestedEvents { return ["type": "process", "command": script.path, "args": [platform], "timeoutMs": 10_000] }
        return ["type": "command", "command": command(for: event)]
    }

    /// Both events registered. An installation from before the start line (only `Stop`) reads as
    /// `needsUpgrade`; `install` completes it.
    public func isInstalled() -> Bool { installedEvents().count == events.count }
    public func needsUpgrade() -> Bool { let installed = installedEvents(); return !installed.isEmpty && installed.count < events.count }
    public func installedEvents() -> [String] {
        guard let object = try? read().object else { return [] }
        return events.filter { event in groups(object, event).contains { ownsEntry($0, event) } }
    }

    /// Writes the forwarder and adds the missing hook entries. Never replaces a settings file it cannot parse.
    public func install(forwarder: Data) throws {
        var (object, original) = try read()
        try writeScript(forwarder)
        var hooks = object[container] as? [String: Any] ?? [:]
        var changed = false
        if nestedEvents {
            // ZCode only runs its hooks with `hooks.enabled`; switching it on for the user is
            // part of installing, but an explicit off is the user's word and stops the install.
            if hooks["enabled"] as? Bool == false { throw HookInstallFailure.switchedOff }
            if hooks["enabled"] == nil { hooks["enabled"] = true; changed = true }
        }
        var eventMap = nestedEvents ? hooks["events"] as? [String: Any] ?? [:] : hooks
        for event in events {
            let groups = eventMap[event] as? [Any] ?? []
            // ZCode's first installation (2026-10-15) used the shell `command` form; it moves to
            // the `process` form so only one entry of ours ever remains.
            let cleaned = nestedEvents ? groups.removingLegacyZCodeEntries(command: command) : groups
            if cleaned.count != groups.count {
                if cleaned.isEmpty { eventMap.removeValue(forKey: event) } else { eventMap[event] = cleaned }
                changed = true
            }
            guard !cleaned.contains(where: { ownsEntry($0, event) }) else { continue }
            var updated = cleaned
            if named {
                updated.append(entry(for: event))
            } else {
                updated.append(["hooks": [entry(for: event)]])
            }
            eventMap[event] = updated; changed = true
        }
        guard changed else { return }
        if nestedEvents {
            hooks["events"] = eventMap
            object[container] = hooks
        } else {
            object[container] = eventMap
        }
        try write(object, replacing: &original)
    }

    public func uninstall() throws {
        var (object, original) = try read()
        guard original != nil, var hooks = object[container] as? [String: Any] else { return }
        var eventMap = nestedEvents ? hooks["events"] as? [String: Any] ?? [:] : hooks
        var changed = false
        for event in events {
            guard let groups = eventMap[event] as? [Any], groups.contains(where: { ownsEntry($0, event) }) else { continue }
            let kept: [Any]
            if named {
                kept = groups.filter { !isEntry($0, event) }
            } else {
                kept = groups.compactMap { group in
                    guard var value = group as? [String: Any], ownsEntry(value, event) else { return group }
                    let rest = (value["hooks"] as? [Any] ?? []).filter { !isEntry($0, event) && !isLegacyEntry($0) }
                    value["hooks"] = rest
                    return rest.isEmpty && Set(value.keys).isSubset(of: ["hooks", "matcher"]) ? nil : value
                }
            }
            if kept.isEmpty { eventMap.removeValue(forKey: event) } else { eventMap[event] = kept }
            changed = true
        }
        guard changed else { return }
        // The named group is Sonori's alone; the shared `hooks` map may hold other agents' hooks,
        // and ZCode's `enabled` switch or timeout stays as the user (or a remaining hook) needs it.
        if nestedEvents {
            if eventMap.isEmpty { hooks.removeValue(forKey: "events") } else { hooks["events"] = eventMap }
            if hooks.isEmpty { object.removeValue(forKey: container) } else { object[container] = hooks }
        } else if eventMap.isEmpty || (named && eventMap.keys.allSatisfy({ $0 == "enabled" })) {
            object.removeValue(forKey: container)
        } else {
            object[container] = eventMap
        }
        try write(object, replacing: &original)
    }

    /// The top-level key holding this platform's events.
    private var container: String { named ? Self.antigravityGroup : "hooks" }
    private func isEntry(_ value: Any, _ event: String) -> Bool {
        guard let hook = value as? [String: Any] else { return false }
        if nestedEvents { return hook["type"] as? String == "process" && hook["command"] as? String == script.path && hook["args"] as? [String] == [platform] }
        return hook["type"] as? String == "command" && hook["command"] as? String == command(for: event)
    }
    /// The shell `command` entry Sonori's first ZCode installation wrote (2026-10-15).
    private func isLegacyEntry(_ value: Any) -> Bool {
        guard let hook = value as? [String: Any] else { return false }
        return nestedEvents && hook["type"] as? String == "command" && hook["command"] as? String == command
    }
    private func ownsEntry(_ group: Any, _ event: String) -> Bool {
        if named { return isEntry(group, event) }
        // ZCode's legacy shell entry still proves this event was installed; `install` migrates it.
        return ((group as? [String: Any])?["hooks"] as? [Any] ?? []).contains { isEntry($0, event) || isLegacyEntry($0) }
    }
    private func groups(_ object: [String: Any], _ event: String) -> [Any] {
        let hooks = object[container] as? [String: Any]
        return (nestedEvents ? hooks?["events"] as? [String: Any] : hooks)?[event] as? [Any] ?? []
    }

    private func read() throws -> (object: [String: Any], original: Data?) {
        if (try? settings.resourceValues(forKeys: [.isSymbolicLinkKey]))?.isSymbolicLink == true { throw HookInstallFailure.symlink }
        guard FileManager.default.fileExists(atPath: settings.path) else { return ([:], nil) }
        let data = try Data(contentsOf: settings)
        if data.allSatisfy({ [9, 10, 13, 32].contains($0) }) { return ([:], data) }
        guard let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { throw HookInstallFailure.unreadableSettings }
        return (object, data)
    }

    /// Backs up the previous file next to it, then replaces atomically if nobody else wrote meanwhile.
    private func write(_ object: [String: Any], replacing original: inout Data?) throws {
        let data = try JSONSerialization.data(withJSONObject: object, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]) + Data("\n".utf8)
        let manager = FileManager.default
        try manager.createDirectory(at: settings.deletingLastPathComponent(), withIntermediateDirectories: true)
        guard (try? Data(contentsOf: settings)) == original else { throw HookInstallFailure.changedConcurrently }
        if let original {
            let stamp = ISO8601DateFormatter().string(from: Date()).replacingOccurrences(of: ":", with: "") + "-" + UUID().uuidString.prefix(8)
            try original.write(to: settings.appendingPathExtension("bak.sonori-" + stamp), options: .withoutOverwriting)
        }
        try data.write(to: settings, options: .atomic)
        original = data
    }

    private func writeScript(_ forwarder: Data) throws {
        let manager = FileManager.default
        let directory = script.deletingLastPathComponent()
        try manager.createDirectory(at: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        if (try? script.resourceValues(forKeys: [.isSymbolicLinkKey]))?.isSymbolicLink == true { throw HookInstallFailure.symlink }
        if (try? Data(contentsOf: script)) != forwarder { try forwarder.write(to: script, options: .atomic) }
        try manager.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
    }
}

private extension [Any] {
    /// Drops the shell `command` entries of Sonori's first ZCode installation, keeping every
    /// other hook (and a group's own `matcher` even when its hooks empty out).
    func removingLegacyZCodeEntries(command: String) -> [Any] {
        compactMap { group in
            guard var value = group as? [String: Any], let hooks = value["hooks"] as? [Any] else { return group }
            let rest = hooks.filter { entry in
                guard let entry = entry as? [String: Any] else { return true }
                return !(entry["type"] as? String == "command" && entry["command"] as? String == command)
            }
            guard rest.count != hooks.count else { return value }
            value["hooks"] = rest
            return rest.isEmpty && Set(value.keys).isSubset(of: ["hooks", "matcher"]) ? nil : value
        }
    }
}
