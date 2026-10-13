import Foundation
import Combine

public enum ContentStyle: String, Codable, CaseIterable, Sendable {
    case concise, decision, custom
    public var label: String { switch self { case .concise: "简洁"; case .decision: "决策汇报"; case .custom: "自定义" } }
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
