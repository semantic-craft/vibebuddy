import Foundation
import Combine
import SonoriCore

/// The personas this process offers: the bundled ones until `configure` points it at the user's
/// folder, then that folder (bundled files copied in once so they can be edited). Reload is
/// explicit — the settings page asks for it — so a half-written file never flips mid-session.
@MainActor final class PersonaLibrary: ObservableObject {
    static let shared = PersonaLibrary()
    @Published private(set) var catalog: PersonaCatalog = PersonaLibraryLoader.bundled()
    @Published private(set) var failures: [String: String] = [:]
    private(set) var directory: URL?

    func configure(directory: URL) {
        self.directory = directory
        reload()
    }
    func reload() {
        guard let directory else { catalog = PersonaLibraryLoader.bundled(); failures = [:]; return }
        let loaded = PersonaLibraryLoader.load(directory: directory)
        catalog = loaded.catalog
        failures = loaded.failures.mapValues { Self.describe($0) }
    }
    func persona(_ id: String?) -> Persona? { catalog[id] }
    enum CreateFailure: Error { case noDirectory, noTemplate }
    /// A new persona file from the bundled 「严肃播报」 template, named 新人设 (2, 3…), reloaded at once.
    @discardableResult func createPersona() throws -> URL {
        guard let directory else { throw CreateFailure.noDirectory }
        guard let template = PersonaLibraryLoader.bundledFiles().first(where: { $0.lastPathComponent == "serious.md" }) else { throw CreateFailure.noTemplate }
        let text = String(decoding: try Data(contentsOf: template), as: UTF8.self)
        let taken = Set(catalog.personas.map(\.id)).union(failures.keys)
        var number = 1
        while taken.contains("custom-\(number)") || FileManager.default.fileExists(atPath: directory.appendingPathComponent("custom-\(number).md").path) { number += 1 }
        let name = number == 1 ? "新人设" : "新人设 \(number)"
        let body = text.split(separator: "\n", omittingEmptySubsequences: false).map { $0.hasPrefix("name:") ? "name: \(name)" : $0.hasPrefix("description:") ? "description: 从「严肃播报」复制，改成你要的口吻" : String($0) }.joined(separator: "\n")
        let url = directory.appendingPathComponent("custom-\(number).md")
        try body.write(to: url, atomically: true, encoding: .utf8)
        reload()
        return url
    }
    /// The file behind a persona id, when the library reads a folder.
    func file(for id: String) -> URL? { directory?.appendingPathComponent(id + ".md") }
    static func describe(_ error: Error) -> String {
        switch error as? Persona.ParseFailure {
        case .missingFrontmatter: "缺少开头的 --- 元数据块"
        case .missingName: "元数据缺少 name"
        case .badVoice(let provider): "voices 里 \(provider) 的音色为空"
        case .unknownProvider(let provider): "voices 里的服务商 \(provider) 不存在"
        case nil: "无法读取：\(String(describing: type(of: error)))"
        }
    }
}
