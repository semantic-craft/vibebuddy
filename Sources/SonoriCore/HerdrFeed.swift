import Foundation
import SonoriAudio

/// Herdr (`herdrdev/herdr`) runs coding agents in terminal panes and tracks each one's state
/// (`idle`, `working`, `blocked`, `done`) from the agent's own reports or from what it draws.
/// It carries no reply text, so Sonori speaks the state alone: a start, a finish, and a
/// "waiting for you". Agents that already reach Sonori through their own hook are left out, so
/// a turn is never spoken twice. Each agent in each project is a speaker of its own. Nothing
/// here is written to disk; `HerdrWatcher` feeds it from Herdr's local socket.
public struct HerdrFeed: Sendable {
    public static let source = "herdr"
    /// Herdr's agent labels for the platforms Sonori hooks natively (Claude Code, Codex,
    /// Antigravity, Grok Build, DeepSeek Harness, ZCode).
    public static let nativeAgents: Set<String> = ["claude", "codex", "agy", "antigravity", "grok", "dsh", "deepseek", "zcode"]

    public enum Status: String, Sendable { case idle, working, blocked, done, unknown }
    /// What a finish or a wait says; the start is `TurnOpening`'s line.
    public enum Line: String, Sendable { case done, blocked }

    struct Pane {
        var agent: String
        var name: String
        var cwd: String?
        var terminal: String
        var status: Status
        /// A turn began (`working`) and has not finished yet, through any number of waits.
        var inTurn: Bool
    }
    private var panes: [String: Pane] = [:]
    public init() {}

    /// Whether Sonori speaks for this Herdr agent label at all.
    public static func speaks(_ agent: String?) -> Bool {
        guard let agent = agent?.lowercased(), !agent.isEmpty else { return false }
        return !nativeAgents.contains(agent) && !nativeAgents.contains { agent.hasPrefix($0 + "-") }
    }

    /// The panes Sonori follows. Known state is taken as is and nothing is spoken: enabling the
    /// platform or reconnecting never replays what happened before.
    public mutating func seed(pane: String, agent: String?, display: String?, status: Status, cwd: String?, terminal: String) {
        guard let agent, Self.speaks(agent) else { panes[pane] = nil; return }
        panes[pane] = Pane(agent: agent.lowercased(), name: Self.displayName(agent: agent, display: display), cwd: cwd, terminal: terminal,
                           status: status, inTurn: status == .working || status == .blocked)
    }
    public mutating func forget(pane: String) { panes[pane] = nil }
    public mutating func retain(panes kept: Set<String>) { panes = panes.filter { kept.contains($0.key) } }
    public var followed: Set<String> { Set(panes.keys) }

    /// A status change of a followed pane, as a report to speak, or nil when it says nothing new.
    public mutating func update(pane id: String, status: Status, at date: Date = .now) -> HookCompletion? {
        guard var pane = panes[id], pane.status != status else { return nil }
        defer { panes[id] = pane }
        let previous = pane.status
        pane.status = status
        let phase: TurnPhase, kind: String
        switch status {
        case .working:
            // Resuming after an approval is the same turn, not a new start.
            guard !pane.inTurn else { return nil }
            pane.inTurn = true; phase = .started; kind = "start"
        case .blocked:
            guard previous != .blocked else { return nil }
            pane.inTurn = true; phase = .finished; kind = Line.blocked.rawValue
        case .idle, .done:
            // `done` turns `idle` once the user looks at the pane: that is not a second finish.
            guard pane.inTurn else { return nil }
            pane.inTurn = false; phase = .finished; kind = Line.done.rawValue
        case .unknown:
            return nil
        }
        let project = pane.cwd.flatMap(ProjectKey.resolve)
        var completion = HookCompletion(source: Self.source, session: pane.terminal,
                                        nativeID: "\(kind):\(pane.terminal):\(Int(date.timeIntervalSince1970 * 1000))",
                                        text: phase == .started ? "" : Self.line(Line(rawValue: kind)!, .chinese),
                                        context: nil, occurredAt: date, workspace: pane.cwd)
        completion.phase = phase
        completion.speaker = ProjectKey(key: pane.agent + "|" + (project?.key ?? "none"),
                                        name: project.map { "\(pane.name) · \($0.name)" } ?? pane.name)
        return completion
    }

    static let lines: [Line: [VoiceLanguage: String]] = [
        .done: [.chinese: "完成了。", .english: "Done.", .japanese: "完了しました。", .korean: "완료했습니다."],
        .blocked: [.chinese: "在等你确认。", .english: "Waiting for your confirmation.", .japanese: "確認を待っています。", .korean: "확인을 기다리고 있습니다."]
    ]
    public static func line(_ line: Line, _ language: VoiceLanguage) -> String {
        lines[line]?[language] ?? lines[line]![.chinese]!
    }
    /// The fixed line a Herdr finish or wait is spoken as, from its native ID; nil for other reports.
    public static func line(nativeID: String, language: VoiceLanguage) -> String? {
        guard let kind = nativeID.split(separator: ":").first.flatMap({ Line(rawValue: String($0)) }) else { return nil }
        return line(kind, language)
    }
    static func displayName(agent: String, display: String?) -> String {
        if let display = display?.trimmingCharacters(in: .whitespacesAndNewlines), !display.isEmpty { return String(display.prefix(60)) }
        let known = ["opencode": "OpenCode", "qwen": "Qwen Code", "kimi": "Kimi Code", "copilot": "Copilot", "qodercli": "Qoder",
                     "mastracode": "MastraCode", "gemini": "Gemini CLI", "cursor": "Cursor Agent", "kilo": "Kilo Code", "omp": "OMP"]
        return known[agent.lowercased()] ?? String(agent.prefix(1).uppercased() + agent.dropFirst().prefix(59))
    }
}
