import Foundation

public enum ProgressTier: String, Codable, Sendable {
    case cue, milestone
    public var label: String { self == .cue ? "提示音" : "里程碑" }
    public var symbol: String { self == .cue ? "bell" : "star.fill" }
}

extension MilestoneRule {
    /// A turn's start is spoken whenever the rule speaks at all: it has no text to match keywords.
    public func tier(for report: Report) -> ProgressTier {
        report.phase == .started ? (effectiveAnnouncement == .chimeOnly ? .cue : .milestone) : tier(for: report.text)
    }
    public func tier(for text: String) -> ProgressTier {
        if effectiveAnnouncement == .chimeOnly { return .cue }
        if effectiveAnnouncement == .all { return .milestone }
        let terms = ["★", "[里程碑]", "milestone"] + keywords
        return terms.contains { term in
            let term = term.trimmingCharacters(in: .whitespacesAndNewlines)
            return !term.isEmpty && text.range(of: term, options: [.caseInsensitive]) != nil
        } ? .milestone : .cue
    }
}

/// Deterministic local cues; IDs persist independently of translated display names.
public enum ProgressChime: String, CaseIterable, Codable, Sendable {
    case bell, wood, drop, wind, triangle, glass, pluck, pulse, soft, rise
    public var label: String {
        switch self {
        case .bell: "钟声"; case .wood: "木鱼"; case .drop: "水滴"; case .wind: "风铃"; case .triangle: "三角铁"
        case .glass: "玻璃"; case .pluck: "拨弦"; case .pulse: "双响"; case .soft: "轻音"; case .rise: "上扬"
        }
    }
    public static func assign(in agents: inout [AgentProfile], preferences: SourcePreferences? = nil) {
        for department in Set(agents.map(\.department)) {
            var used = Set<ProgressChime>()
            for i in agents.indices where agents[i].department == department && agents[i].overridesDefaults == nil {
                let existing = ProgressChime(rawValue: agents[i].chime)
                let choice = existing.flatMap { used.contains($0) ? nil : $0 }
                    ?? allCases.first { !used.contains($0) }
                    ?? allCases[agents[..<i].filter { $0.department == department }.count % allCases.count]
                agents[i].chime = choice.rawValue; used.insert(choice)
            }
        }
        for i in agents.indices where agents[i].overridesDefaults != nil && ProgressChime(rawValue: agents[i].chime) == nil {
            let source = agents[i].id.source
            let stagger = preferences?.defaults?[source]?.automaticallySeparateVoices == true
            let count = agents[..<i].filter { $0.id.source == source }.count
            agents[i].chime = allCases[stagger ? count % allCases.count : 0].rawValue
        }
    }
}

public enum RequirementContext {
    public static func bounded(_ text: String?) -> String? {
        guard let text, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
        return String(text.prefix(2000))
    }
    public static func text(_ content: Any?) -> String? {
        if let text = content as? String { return bounded(text) }
        guard let blocks = content as? [[String: Any]] else { return nil }
        return bounded(blocks.filter { ["text", "input_text"].contains($0["type"] as? String ?? "") }.compactMap { $0["text"] as? String }.joined(separator: "\n"))
    }
}
