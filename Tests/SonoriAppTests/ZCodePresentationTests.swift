import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class ZCodePresentationTests: XCTestCase {
    func testPlatformsAreOffUntilEnabledAndUseRecognizableMarks() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let model = AppModel(store: store, startMonitoring: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()), sourceRoots: SourceRoots(home: root))
        for source in ["zcode", "deepseek-harness"] {
            XCTAssertFalse(model.sourceEnabled(source))
            XCTAssertNotEqual(PlatformInfo.info(for: source).name, "其他平台")
            let mark = BrandMark.platform(source)
            XCTAssertNotNil(mark.path)
            XCTAssertFalse(SVGPathParser.path(mark.path!).isEmpty)
            model.setPlatformEnabled(source, true)
            XCTAssertTrue(model.sourceEnabled(source))
            model.setPlatformEnabled(source, false)
            XCTAssertFalse(model.sourceEnabled(source))
        }
    }
}
