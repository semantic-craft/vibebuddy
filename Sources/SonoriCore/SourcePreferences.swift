import Foundation

/// Which platforms report, and what their unedited speakers follow. Keys from the file-source
/// era (`disabledSources`, `autoReceive`, `grokScope`, …) are ignored when an old state file is read.
public struct SourcePreferences: Codable, Equatable, Sendable {
    /// Keyed by `Platform.id`. Absent entries inherit globally.
    public var defaults: [String: PlatformDefaults]?
    public var hookDisabledSources: Set<String>?
    public var hookEnabledSources: Set<String>?
    /// Whether a turn's start (`UserPromptSubmit`) is spoken too; nil is on. Finished turns always are.
    public var turnStartAnnouncements: Bool?
    public var announcesTurnStart: Bool { turnStartAnnouncements ?? true }
    /// Whether a finished turn is spoken; nil is on. Off keeps the hook acknowledged and nothing queued.
    public var turnFinishAnnouncements: Bool?
    public var announcesTurnFinish: Bool { turnFinishAnnouncements ?? true }
    public init() {}
    /// The platform master switch by id. A platform this build does not know has no switch
    /// and is on; the hook decoder only produces known ones.
    public func isEnabled(platform: String) -> Bool { Platform.named(platform)?.isEnabled(in: self) ?? true }
    /// Ignores ids this build does not know.
    public mutating func setEnabled(platform: String, _ enabled: Bool) { Platform.named(platform)?.setEnabled(enabled, in: &self) }
}

/// Where the agents' own configuration lives (`~/.claude`, `~/.codex`), and the account scope
/// their sessions are filed under. Isolated instances point `home` at a fixture folder.
public struct SourceRoots: Sendable {
    public let home: URL
    public let localScope: String
    public let grokHome: URL
    public init(home: URL, localScope: String = "local:\(NSUserName())", grokHome: URL? = nil) {
        self.home = home.resolvingSymlinksInPath(); self.localScope = localScope
        self.grokHome = grokHome ?? home.appendingPathComponent(".grok")
    }
    /// Codex keeps the scope its rollout reader used, so speakers imported from 0.7 keep their identity.
    public func scope(for source: String) -> String {
        source == "codex" ? localScope + ":codex-rollout" : localScope + ":" + source
    }
}
