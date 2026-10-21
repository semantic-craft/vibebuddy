import Foundation

/// One agent tool that produces reports (GLOSSARY: 平台). Every platform reports through the
/// local hook endpoint: the agent's own hook (Claude Code and Codex `Stop`, the DeepSeek
/// Harness plugin, Antigravity's `PreInvocation`/`Stop`) posts each turn. Only Antigravity's
/// payload lacks the text, so for it alone Sonori reads the transcript the hook names. Grok Bot
/// has no local hook; Sonori watches its client cache instead (`GrokBotCache`). Herdr reports
/// only agent states, which Sonori subscribes to over Herdr's local socket (`HerdrFeed`). The registry
/// below is the only place that lists platforms; everything else asks it.
public struct Platform: Hashable, Sendable, Identifiable {
    /// Which speaker voices a session (#176).
    public enum SpeakerPolicy: Sendable {
        /// All sessions share the platform speaker.
        case platform
        /// Sessions are voiced by the speaker of their code project, else the platform speaker.
        case project
    }
    public let id: String
    public let name: String
    /// Off until the user enables it (installing the hook enables it).
    public let requiresOptIn: Bool
    public let speakerPolicy: SpeakerPolicy
    /// Sessions come and go; every hook platform's sessions do.
    public var isShortLived: Bool { true }

    public init(id: String, name: String, requiresOptIn: Bool, speakerPolicy: SpeakerPolicy) {
        self.id = id; self.name = name; self.requiresOptIn = requiresOptIn; self.speakerPolicy = speakerPolicy
    }

    /// In display order.
    public static let all: [Platform] = [
        .init(id: "claude-code", name: "Claude Code", requiresOptIn: true, speakerPolicy: .project),
        .init(id: "codex", name: "Codex", requiresOptIn: false, speakerPolicy: .project),
        .init(id: "deepseek-harness", name: "DeepSeek Harness", requiresOptIn: true, speakerPolicy: .platform),
        .init(id: AntigravityHook.source, name: "Antigravity", requiresOptIn: true, speakerPolicy: .project),
        .init(id: GrokBuildHook.source, name: "Grok Build", requiresOptIn: true, speakerPolicy: .project),
        // Each bot is a speaker of its own, filed like a project (`GrokBotFeed`).
        .init(id: GrokBotCache.source, name: "Grok Bot", requiresOptIn: true, speakerPolicy: .project),
        // Each agent in each project Herdr runs is a speaker (`HerdrFeed`).
        .init(id: HerdrFeed.source, name: "Herdr", requiresOptIn: true, speakerPolicy: .project)
    ]
    private static let byID = Dictionary(uniqueKeysWithValues: all.map { ($0.id, $0) })
    public static func named(_ id: String) -> Platform? { byID[id] }
    /// The platform's name, or the raw id for a platform this build does not know.
    public static func name(of id: String) -> String { named(id)?.name ?? id }

    /// The platform master switch.
    public func isEnabled(in preferences: SourcePreferences) -> Bool {
        !(preferences.hookDisabledSources ?? []).contains(id)
            && (!requiresOptIn || preferences.hookEnabledSources?.contains(id) == true)
    }
    public func setEnabled(_ enabled: Bool, in preferences: inout SourcePreferences) {
        preferences.hookDisabledSources = Self.toggled(preferences.hookDisabledSources, id, !enabled)
        preferences.hookEnabledSources = Self.toggled(preferences.hookEnabledSources, id, enabled)
    }
    /// A platform the user has never switched either way (as opposed to one they paused).
    public func awaitsOptIn(in preferences: SourcePreferences) -> Bool {
        requiresOptIn && preferences.hookEnabledSources?.contains(id) != true && preferences.hookDisabledSources?.contains(id) != true
    }
    private static func toggled<T>(_ set: Set<T>?, _ member: T, _ present: Bool) -> Set<T> {
        var set = set ?? []
        if present { set.insert(member) } else { set.remove(member) }
        return set
    }
}
