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
