import XCTest
@testable import SonoriCore

/// Fixtures follow the Stop/SubagentStop examples in Claude Code's hooks reference
/// (code.claude.com/docs/en/hooks); no real ~/.claude data is read.
@MainActor final class ClaudeCodeHookTests: XCTestCase {
    private func fixture(_ name: String) throws -> Data {
        try Data(contentsOf: XCTUnwrap(Bundle.module.url(forResource: name, withExtension: "json", subdirectory: "Fixtures")))
    }
    private func temporary() -> URL {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriClaude-\(UUID())")
        addTeardownBlock { try? FileManager.default.removeItem(at: url) }
        return url
    }

    func testStopIsOptInOneReportPerTurnAndSubagentsAreNotSpoken() throws {
        let root = temporary()
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let roots = SourceRoots(home: root, localScope: "local:fixture")
        let completion = try XCTUnwrap(HookPayload.decode(fixture("claude-code-stop"), agent: "claude-code"))
        XCTAssertEqual(completion.text, "I've completed the refactoring. Here's a summary...")
        XCTAssertNil(try HookPayload.decode(fixture("claude-code-subagent-stop"), agent: "claude-code"))

        XCTAssertEqual(.disabled, try HookIngest.receive(completion, in: store, roots: roots)) // new source is off by default
        try store.update { var prefs = $0.sourcePreferences ?? SourcePreferences(); prefs.setEnabled(platform: "claude-code", true); $0.sourcePreferences = prefs }
        XCTAssertEqual(.received(1), try HookIngest.receive(completion, in: store, roots: roots, silent: true))
        let retry = try XCTUnwrap(HookPayload.decode(fixture("claude-code-stop"), agent: "claude-code"))
        XCTAssertEqual(.duplicate, try HookIngest.receive(retry, in: store, roots: roots, silent: true))

        var next = try XCTUnwrap(JSONSerialization.jsonObject(with: fixture("claude-code-stop")) as? [String: Any])
        next["last_assistant_message"] = "Second turn finished."
        let second = try XCTUnwrap(HookPayload.decode(JSONSerialization.data(withJSONObject: next), agent: "claude-code"))
        XCTAssertEqual(.received(1), try HookIngest.receive(second, in: store, roots: roots, silent: true))
        XCTAssertEqual(store.snapshot.reports.count, 2)
        XCTAssertEqual(Set(store.snapshot.reports.map(\.agent)).count, 1, "one session keeps one identity")
        XCTAssertEqual(store.snapshot.reports.first?.agent.platformSpeakerID, .platformSpeaker("claude-code"))
    }

    func testInstallerKeepsOtherSettingsAndRemovesOnlyItsEntry() throws {
        let home = temporary()
        let installer = try HookInstaller(home: home, platform: ClaudeCodeHook.source)
        try FileManager.default.createDirectory(at: installer.settings.deletingLastPathComponent(), withIntermediateDirectories: true)
        let original: [String: Any] = [
            "model": "opus", "env": ["FOO": "1"], "futureKey": ["nested": [1, 2.5, true]],
            "permissions": ["allow": ["Bash(ls:*)"]],
            "hooks": ["Stop": [["hooks": [["type": "command", "command": "afplay done.aiff"]]]],
                      "PreToolUse": [["matcher": "Bash", "hooks": [["type": "command", "command": "check"]]]]]
        ]
        try JSONSerialization.data(withJSONObject: original).write(to: installer.settings)
        XCTAssertFalse(installer.isInstalled())

        try installer.install(forwarder: Data("#!/bin/bash\n".utf8))
        try installer.install(forwarder: Data("#!/bin/bash\n".utf8))
        XCTAssertTrue(installer.isInstalled())
        let installed = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: installer.settings)) as? [String: Any])
        for key in ["model", "env", "futureKey", "permissions"] {
            XCTAssertEqual(installed[key] as? NSObject, original[key] as? NSObject, key)
        }
        let hooks = try XCTUnwrap(installed["hooks"] as? [String: Any])
        XCTAssertEqual(hooks["PreToolUse"] as? NSObject, (original["hooks"] as? [String: Any])?["PreToolUse"] as? NSObject)
        XCTAssertEqual((hooks["Stop"] as? [Any])?.count, 2, "other Stop hook kept, ours added once")
        XCTAssertTrue(FileManager.default.isExecutableFile(atPath: installer.script.path))
        let backups = try FileManager.default.contentsOfDirectory(atPath: installer.settings.deletingLastPathComponent().path).filter { $0.contains(".bak.sonori-") }
        XCTAssertEqual(backups.count, 1, "the idempotent second install writes nothing")

        try installer.uninstall()
        XCTAssertFalse(installer.isInstalled())
        let removed = try JSONSerialization.jsonObject(with: Data(contentsOf: installer.settings)) as? NSObject
        XCTAssertEqual(removed, original as NSObject)
    }

    func testInstallerRefusesUnreadableSettings() throws {
        let installer = try HookInstaller(home: temporary(), platform: ClaudeCodeHook.source)
        try FileManager.default.createDirectory(at: installer.settings.deletingLastPathComponent(), withIntermediateDirectories: true)
        let broken = Data(#"{"model": "opus""#.utf8)
        try broken.write(to: installer.settings)
        XCTAssertThrowsError(try installer.install(forwarder: Data())) { XCTAssertEqual($0 as? HookInstallFailure, .unreadableSettings) }
        XCTAssertEqual(try Data(contentsOf: installer.settings), broken)
    }
}
