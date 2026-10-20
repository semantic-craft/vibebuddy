import Foundation
import Combine

/// The shape of a spoken summary: how it is structured and how long it may run. Independent of
/// the persona (wording) and the voice (#262). Stored by raw value; "decision" is the pre-#262
/// name of 详细 and still decodes.
public enum ContentStyle: String, Codable, CaseIterable, Sendable {
    case concise, detailed, action, custom
    public var label: String { switch self { case .concise: "简短"; case .detailed: "详细"; case .action: "行动优先"; case .custom: "自定义" } }
    /// What the settings page says under the picker.
    public var help: String {
        switch self {
        case .concise: "两到三句：做了什么、结果、要不要你处理。"
        case .detailed: "展开原文里的经过、依据、结果和取舍；没有的不补。"
        case .action: "第一句就是你下一步能做的事，再说刚完成什么、还有几件待你决定。按 i-have-adhd 规则整形。"
        case .custom: "你的表达偏好；事实、语言和长度约束仍然生效。"
        }
    }
    /// The ceiling for CJK output and for alphabetic output (roughly the same airtime).
    public var limits: (cjk: Int, alphabetic: Int) {
        switch self {
        case .concise: (150, 600)
        case .detailed: (500, 2000)
        case .action: (200, 800)
        case .custom: (300, 1200)
        }
    }
    public init(from decoder: Decoder) throws {
        let raw = try decoder.singleValueContainer().decode(String.self)
        guard let value = ContentStyle(rawValue: raw) ?? (raw == "decision" ? .detailed : nil) else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "unknown content style \(raw)"))
        }
        self = value
    }
}
public struct ContentStyleConfiguration: Codable, Equatable, Sendable {
    public var style: ContentStyle = .concise
    public var customPrompt = ""
    public init() {}
    public var isValid: Bool { customPrompt.count <= 2000 && (style != .custom || !customPrompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) }
}
/// Small independent preferences file; never rewrites report bodies or the inbox.
@MainActor public final class ContentStyleStore: ObservableObject {
    @Published public private(set) var configuration: ContentStyleConfiguration
    private let url: URL
    public init(url: URL) {
        self.url = url
        let decoded = (try? Data(contentsOf: url)).flatMap { try? JSONDecoder().decode(ContentStyleConfiguration.self, from: $0) }
        configuration = decoded?.isValid == true ? decoded! : ContentStyleConfiguration()
    }
    public func save(_ value: ContentStyleConfiguration) throws {
        guard value.isValid else { throw TextProcessingFailure.configuration }
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try JSONEncoder().encode(value).write(to: url, options: .atomic)
        configuration = value
    }
}
