import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class TextServiceCredentialsTests: XCTestCase {
    func testBlankKeySurvivesEditsProviderReplacementAndDisableDeletesKey() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let credentials = TextServiceCredentials(inMemory: true)
        var settings = TextServiceSettings()
        settings.provider = .custom; settings.endpoint = "https://example.test/first"; settings.model = "first"
        try credentials.configure(settings, key: "fixture-old", reading: ReadingSettings(), store: store)
        let id = try XCTUnwrap(store.snapshot.textService?.id)
        settings.endpoint = "https://example.test/second"; settings.model = "second"
        try credentials.configure(settings, key: "", reading: ReadingSettings(), store: store)
        XCTAssertEqual(store.snapshot.textService?.id, id)
        XCTAssertEqual(credentials.read(id), "fixture-old")
        settings.provider = .openai
        XCTAssertThrowsError(try credentials.configure(settings, key: "", reading: ReadingSettings(), store: store))
        try credentials.configure(settings, key: "fixture-new", reading: ReadingSettings(), store: store)
        XCTAssertEqual(credentials.read(id), "fixture-new")
        try credentials.disable(store: store)
        XCTAssertNil(credentials.read(id))
        XCTAssertNil(store.snapshot.textService)
    }
}
