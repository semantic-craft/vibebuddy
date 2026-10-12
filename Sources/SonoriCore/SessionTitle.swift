import Foundation

/// Display-only cleanup; report requirement context and source identity stay unchanged.
public enum SessionTitle {
    public static func userMessage(_ value: String?) -> String? {
        guard var text = value?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty else { return nil }
        // Keep user-request contents, but discard recognized system preambles.
        // Unknown markup and paths are user text, not commands to strip.
        text = text.replacingOccurrences(of: #"(?i)</?(?:user_request|user_query)\s*>"#, with: "", options: .regularExpression)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        while !text.isEmpty {
            text = text.replacingOccurrences(of: #"^(?:/[A-Za-z][A-Za-z0-9_-]*(?:\s+|$))+"#, with: "", options: .regularExpression)
            text = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if text.lowercased().hasPrefix("# agents.md instructions") {
                guard let end = text.range(of: "</INSTRUCTIONS>", options: .caseInsensitive) else { return nil }
                text = String(text[end.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
                continue
            }
            let tags = ["INSTRUCTIONS", "environment_context", "permissions instructions", "collaboration_mode", "system-reminder", "developer_instructions"]
            guard let tag = tags.first(where: { text.lowercased().hasPrefix("<\($0.lowercased())>") }) else { break }
            guard let end = text.range(of: "</\(tag)>", options: .caseInsensitive) else { return nil }
            text = String(text[end.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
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
