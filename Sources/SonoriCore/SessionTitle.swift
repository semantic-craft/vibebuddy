import Foundation

/// Display-only cleanup; report requirement context and source identity stay unchanged.
public enum SessionTitle {
    public static func userMessage(_ value: String?) -> String? {
        // Preambles are a few KB; never scan or copy whole long messages.
        guard var text = value.map({ String($0.prefix(32_000)) })?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty else { return nil }
        // Keep user-request contents, but discard recognized system preambles.
        // Unknown markup and paths are user text, not commands to strip.
        text = text.replacingOccurrences(of: #"(?i)</?(?:user_request|user_query)\s*>"#, with: "", options: .regularExpression)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        while !text.isEmpty {
            text = text.replacingOccurrences(of: #"^(?:/[A-Za-z][A-Za-z0-9_-]*(?:\s+|$))+"#, with: "", options: .regularExpression)
            text = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if text.range(of: "# agents.md instructions", options: [.anchored, .caseInsensitive]) != nil {
                guard let end = text.range(of: "</INSTRUCTIONS>", options: .caseInsensitive) else { return nil }
                text = String(text[end.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
                continue
            }
            // Codex app-connector context blocks (e.g. <external_codex_apps_open_page>).
            if text.range(of: "<external_codex_apps", options: [.anchored, .caseInsensitive]) != nil,
               let close = text.range(of: ">", options: [], range: text.startIndex..<text.endIndex) {
                let tag = String(text[text.index(after: text.startIndex)..<close.lowerBound])
                guard let end = text.range(of: "</\(tag)>", options: .caseInsensitive) else { return nil }
                text = String(text[end.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
                continue
            }
            let tags = ["INSTRUCTIONS", "environment_context", "permissions instructions", "collaboration_mode", "system-reminder", "developer_instructions"]
            guard let tag = tags.first(where: { text.range(of: "<\($0)>", options: [.anchored, .caseInsensitive]) != nil }) else { break }
            guard let end = text.range(of: "</\(tag)>", options: .caseInsensitive) else { return nil }
            text = String(text[end.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        // Codex app actions (e.g. "resolve review comments") wrap generated context.
        if text.range(of: "<user_action>", options: [.anchored, .caseInsensitive]) != nil {
            let action = text.range(of: #"<action>[^<]{1,40}</action>"#, options: .regularExpression)
                .map { String(text[$0].dropFirst("<action>".count).dropLast("</action>".count)).trimmingCharacters(in: .whitespaces) }
            return action == "review" ? "处理审查意见" : action.map { "操作 · \($0)" } ?? "操作"
        }
        // Codex /review prompts are generated boilerplate; name them by their base branch.
        if text.hasPrefix("Review the code change") {
            let branch = text.range(of: #"base branch '([^']+)'"#, options: .regularExpression)
                .map { String(text[$0].dropFirst("base branch '".count).dropLast()) }
            return branch.map { "代码审查 · \($0)" } ?? "代码审查"
        }
        // Titles are short; never normalise a whole long message (lineup sorting calls this often).
        let result = text.prefix(200).split(whereSeparator: { $0.isWhitespace }).joined(separator: " ")
        return result.isEmpty ? nil : result
    }

    public static func displayName(title: String?, project: String? = nil) -> String {
        if let title = userMessage(title) {
            return String(title.prefix(24)) + (title.count > 24 ? "…" : "")
        }
        return "\(project.flatMap { $0.isEmpty || $0 == "/" ? nil : $0 } ?? "项目") · 会话"
    }
}
