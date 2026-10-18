import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class TextServiceCredentialsTests: XCTestCase {
    func testBlankKeySurvivesEditsProviderReplacementAndDisableDeletesKey() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let credentials = TextServiceCredentials(inMemory: true)
        var settings = TextServiceSettings()
        settings.provider = .custom; settings.endpoint = "https://example.test/first"; settings.model = "first"
        try await credentials.configure(settings, key: "fixture-old", reading: ReadingSettings(), store: store)
        let id = try XCTUnwrap(store.snapshot.textService?.id)
        settings.endpoint = "https://example.test/second"; settings.model = "second"
        try await credentials.configure(settings, key: "", reading: ReadingSettings(), store: store)
        XCTAssertEqual(store.snapshot.textService?.id, id)
        var stored = try await credentials.read(id)
        XCTAssertEqual(stored, "fixture-old")
        settings.provider = .openai
        do {
            try await credentials.configure(settings, key: "", reading: ReadingSettings(), store: store)
            XCTFail("换服务商且无密钥时 configure 应当抛错")
        } catch {}
        try await credentials.configure(settings, key: "fixture-new", reading: ReadingSettings(), store: store)
        stored = try await credentials.read(id)
        XCTAssertEqual(stored, "fixture-new")
        try await credentials.disable(store: store)
        stored = try await credentials.read(id)
        XCTAssertNil(stored)
        XCTAssertNil(store.snapshot.textService)
    }
}
