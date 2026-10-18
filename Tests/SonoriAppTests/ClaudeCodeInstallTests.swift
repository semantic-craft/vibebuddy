import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class ClaudeCodeInstallTests: XCTestCase {
    /// The settings button path: bundled forwarder, hook entry, and reception turned on together.
    func testInstallFromSettingsWritesBundledForwarderAndEnablesReception() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriClaudeApp-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let model = AppModel(store: store, startMonitoring: false, sourceRoots: SourceRoots(home: root.appendingPathComponent("home")))
        XCTAssertFalse(model.sourceEnabled("claude-code"))
        XCTAssertFalse(model.claudeHookInstalled())

        XCTAssertTrue(model.setClaudeHookInstalled(true).hasPrefix("已安装"))
        XCTAssertTrue(model.claudeHookInstalled())
        XCTAssertTrue(model.sourceEnabled("claude-code"))
        let installer = ClaudeCodeHook.Installer(home: model.sourceRoots.home)
        let bundled = try XCTUnwrap(Bundle.module.url(forResource: "sonori-hook", withExtension: "sh", subdirectory: "Resources"))
        XCTAssertEqual(try Data(contentsOf: installer.script), try Data(contentsOf: bundled))

        _ = model.setClaudeHookInstalled(false)
        XCTAssertFalse(model.claudeHookInstalled())
    }
}
