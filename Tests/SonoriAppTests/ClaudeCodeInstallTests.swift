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
            let hooks = try XCTUnwrap(object["hooks"] as? [String: Any])
            XCTAssertEqual(Set(hooks.keys), ["UserPromptSubmit", "Stop"], "the turn's start and end, nothing else")
            for event in HookInstaller.events {
                let groups = try XCTUnwrap(hooks[event] as? [[String: Any]], event)
                XCTAssertEqual(groups.count, 1, event)
                XCTAssertTrue(((groups[0]["hooks"] as? [[String: String]])?.first?["command"] ?? "").hasSuffix(" " + platform), event)
            }

            _ = model.setHookInstalled(platform, false)
            XCTAssertFalse(model.hookInstalled(platform))
            XCTAssertNil((try JSONSerialization.jsonObject(with: Data(contentsOf: installer.settings)) as? [String: Any])?["hooks"], "both entries removed together")
        }
        XCTAssertEqual(try AppModel(store: InboxStore(url: FileManager.default.temporaryDirectory.appendingPathComponent("SonoriHookApp-\(UUID())/inbox.json")), housekeeping: false)
            .setHookInstalled("deepseek-harness", true), "DeepSeek Harness 的接入由其自己的插件完成，Sonori 不写它的配置")
    }

    /// A hook file written by the previous release has only Sonori's `Stop` entry. On that build
    /// `isInstalled` was true and launch changed nothing, so the start line never arrived; now the
    /// launch path completes the installation and leaves the user's other hooks alone.
    func testStopOnlyInstallationIsUpgradedAtLaunch() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriHookUpgrade-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let home = root.appendingPathComponent("home")
        let installer = try HookInstaller(home: home, platform: CodexHook.source)
        try FileManager.default.createDirectory(at: installer.settings.deletingLastPathComponent(), withIntermediateDirectories: true)
        let own: [String: Any] = ["type": "command", "command": installer.command]
        let other: [String: Any] = ["type": "command", "command": "afplay done.aiff"]
        let legacy: [String: Any] = ["hooks": ["Stop": [["hooks": [other]], ["hooks": [own]]]], "features": ["codex_hooks": true]]
        try JSONSerialization.data(withJSONObject: legacy).write(to: installer.settings)
        XCTAssertFalse(installer.isInstalled()); XCTAssertTrue(installer.needsUpgrade())
        XCTAssertEqual(installer.installedEvents(), ["Stop"])

        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let model = AppModel(store: store, housekeeping: false, sourceRoots: SourceRoots(home: home))
        model.upgradeInstalledHooks()
        XCTAssertTrue(installer.isInstalled()); XCTAssertFalse(installer.needsUpgrade())
        let object = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: installer.settings)) as? [String: Any])
        XCTAssertEqual(object["features"] as? NSObject, ["codex_hooks": true] as NSObject)
        let hooks = try XCTUnwrap(object["hooks"] as? [String: Any])
        XCTAssertEqual((hooks["Stop"] as? [Any])?.count, 2, "the other Stop hook and ours, unchanged")
        XCTAssertEqual((hooks["UserPromptSubmit"] as? [[String: Any]])?.count, 1)
        // A never-installed platform is not installed by the upgrade.
        XCTAssertFalse(try HookInstaller(home: home, platform: ClaudeCodeHook.source).isInstalled())
        XCTAssertFalse(FileManager.default.fileExists(atPath: home.appendingPathComponent(".claude/settings.json").path))
    }
}
