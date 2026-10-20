import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class HookInstallTests: XCTestCase {
    /// The settings button path: bundled forwarder, hook entry, and reception turned on together,
    /// for Claude Code (`~/.claude/settings.json`) and Codex (`~/.codex/hooks.json`) alike.
    func testInstallFromSettingsWritesBundledForwarderAndEnablesReception() throws {
        for platform in [ClaudeCodeHook.source, CodexHook.source] {
            let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriHookApp-\(UUID())")
            defer { try? FileManager.default.removeItem(at: root) }
            let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
            let model = AppModel(store: store, housekeeping: false, sourceRoots: SourceRoots(home: root.appendingPathComponent("home")))
            if platform == ClaudeCodeHook.source { XCTAssertFalse(model.sourceEnabled(platform)) }
            XCTAssertFalse(model.hookInstalled(platform))

            XCTAssertTrue(model.setHookInstalled(platform, true).hasPrefix("已安装"), platform)
            XCTAssertTrue(model.hookInstalled(platform))
            XCTAssertTrue(model.sourceEnabled(platform))
            let installer = try HookInstaller(home: model.sourceRoots.home, platform: platform)
            XCTAssertEqual(installer.settings.lastPathComponent, platform == CodexHook.source ? "hooks.json" : "settings.json")
            let bundled = try XCTUnwrap(Bundle.module.url(forResource: "sonori-hook", withExtension: "sh", subdirectory: "Resources"))
            XCTAssertEqual(try Data(contentsOf: installer.script), try Data(contentsOf: bundled))
            let object = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: installer.settings)) as? [String: Any])
            let stop = try XCTUnwrap((object["hooks"] as? [String: Any])?["Stop"] as? [[String: Any]])
            XCTAssertEqual(stop.count, 1)
            XCTAssertTrue(((stop[0]["hooks"] as? [[String: String]])?.first?["command"] ?? "").hasSuffix(" " + platform))

            _ = model.setHookInstalled(platform, false)
            XCTAssertFalse(model.hookInstalled(platform))
        }
        XCTAssertEqual(try AppModel(store: InboxStore(url: FileManager.default.temporaryDirectory.appendingPathComponent("SonoriHookApp-\(UUID())/inbox.json")), housekeeping: false)
            .setHookInstalled("deepseek-harness", true), "DeepSeek Harness 的接入由其自己的插件完成，Sonori 不写它的配置")
    }
}
