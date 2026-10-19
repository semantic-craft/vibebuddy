import Foundation

/// One agent tool that produces reports (GLOSSARY: 平台). The registry below is the only
/// place that lists platforms; everything else asks it instead of keeping its own list.
public struct Platform: Hashable, Sendable, Identifiable {
    /// How reports reach Sonori. File platforms are a `SourceKind`.
    public enum Transport: Sendable { case file, hook, yobiru }
    /// Which speaker voices a session (#176).
    public enum SpeakerPolicy: Sendable {
        /// Every agent is its own speaker (Grok Bot roles).
        case perAgent
        /// All sessions share the platform speaker.
        case platform
        /// Sessions are voiced by the speaker of their code project, else the platform speaker.
        case project
    }
    public let id: String
    public let name: String
    public let transport: Transport
    /// Also accepts completions through the local hook endpoint.
    public let acceptsHooks: Bool
    /// Off until the user enables it. Every platform added after 2026-10-13 must set this;
    /// migration never turns a platform on.
    public let requiresOptIn: Bool
    /// Sessions come and go (as opposed to long-lived bots and accounts).
    public let isShortLived: Bool
    public let speakerPolicy: SpeakerPolicy

    public init(id: String, name: String, transport: Transport, acceptsHooks: Bool = false, requiresOptIn: Bool,
                isShortLived: Bool, speakerPolicy: SpeakerPolicy) {
        self.id = id; self.name = name; self.transport = transport; self.acceptsHooks = acceptsHooks
        self.requiresOptIn = requiresOptIn; self.isShortLived = isShortLived; self.speakerPolicy = speakerPolicy
    }

    /// In display order.
    public static let all: [Platform] = [
        .init(id: "claude-code", name: "Claude Code", transport: .hook, acceptsHooks: true, requiresOptIn: true, isShortLived: true, speakerPolicy: .project),
        .init(id: "zcode", name: "ZCode", transport: .hook, acceptsHooks: true, requiresOptIn: true, isShortLived: true, speakerPolicy: .platform),
        .init(id: "deepseek-harness", name: "DeepSeek Harness", transport: .hook, acceptsHooks: true, requiresOptIn: true, isShortLived: true, speakerPolicy: .platform),
        .init(id: "grok-bot-cache", name: "Grok Bot", transport: .file, requiresOptIn: false, isShortLived: false, speakerPolicy: .perAgent),
        .init(id: "opencode", name: "OpenCode", transport: .hook, acceptsHooks: true, requiresOptIn: false, isShortLived: true, speakerPolicy: .platform),
        .init(id: "codex", name: "Codex", transport: .file, acceptsHooks: true, requiresOptIn: false, isShortLived: true, speakerPolicy: .project),
        .init(id: "cursor", name: "Cursor", transport: .file, acceptsHooks: true, requiresOptIn: false, isShortLived: true, speakerPolicy: .platform),
        .init(id: "grok-build", name: "Grok Build", transport: .file, requiresOptIn: true, isShortLived: true, speakerPolicy: .platform),
        .init(id: "antigravity", name: "Antigravity CLI", transport: .file, requiresOptIn: false, isShortLived: true, speakerPolicy: .platform),
        .init(id: "yobiru", name: "Yobiru", transport: .yobiru, requiresOptIn: false, isShortLived: false, speakerPolicy: .platform)
    ]
    private static let byID = Dictionary(uniqueKeysWithValues: all.map { ($0.id, $0) })
    public static func named(_ id: String) -> Platform? { byID[id] }
    /// The platform's name, or the raw id for a platform this build does not know.
    public static func name(of id: String) -> String { named(id)?.name ?? id }

    public var kind: SourceKind? { transport == .file ? SourceKind(rawValue: id) : nil }

    /// The platform master switch; above automatic reception.
    public func isEnabled(in preferences: SourcePreferences) -> Bool {
        switch transport {
        case .file:
            guard let kind else { return true }
            return !preferences.disabledSources.contains(kind) && (!requiresOptIn || preferences.enabledSources?.contains(kind) == true)
        case .yobiru: return preferences.yobiruEnabled != false
        case .hook:
            return !(preferences.hookDisabledSources ?? []).contains(id)
                && (!requiresOptIn || preferences.hookEnabledSources?.contains(id) == true)
        }
    }
    public func setEnabled(_ enabled: Bool, in preferences: inout SourcePreferences) {
        switch transport {
        case .file:
            guard let kind else { return }
            if enabled { preferences.disabledSources.remove(kind) } else { preferences.disabledSources.insert(kind) }
            if requiresOptIn { preferences.enabledSources = Self.toggled(preferences.enabledSources, kind, enabled) }
        case .yobiru: preferences.yobiruEnabled = enabled
        case .hook:
            preferences.hookDisabledSources = Self.toggled(preferences.hookDisabledSources, id, !enabled)
            preferences.hookEnabledSources = Self.toggled(preferences.hookEnabledSources, id, enabled)
        }
    }
    /// A platform the user has never switched either way (as opposed to one they paused).
    public func awaitsOptIn(in preferences: SourcePreferences) -> Bool {
        guard requiresOptIn else { return false }
        switch transport {
        case .file:
            guard let kind else { return false }
            return preferences.enabledSources?.contains(kind) != true && !preferences.disabledSources.contains(kind)
        case .yobiru: return false
        case .hook:
            return preferences.hookEnabledSources?.contains(id) != true && preferences.hookDisabledSources?.contains(id) != true
        }
    }
    private static func toggled<T>(_ set: Set<T>?, _ member: T, _ present: Bool) -> Set<T> {
        var set = set ?? []
        if present { set.insert(member) } else { set.remove(member) }
        return set
    }
}

extension SourceKind {
    public var platform: Platform { Platform.named(rawValue)! }
}
