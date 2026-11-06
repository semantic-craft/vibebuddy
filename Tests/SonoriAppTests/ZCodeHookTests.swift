import XCTest
@testable import SonoriApp
@testable import SonoriCore

/// Wire fields from zai-org/ZCode v3.17.2 (a9fe401): `packages/contracts/src/hooks/index.ts`
/// for the event names and payloads, `runtime/methods/hooks.ts` for what `runStopHooks` and
/// `runUserPromptSubmitHooks` actually send. No user sessions or credentials.
@MainActor final class ZCodeHookTests: XCTestCase {
    private func temporary() throws -> URL {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriZCode-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: root) }
        return root
    }
    private func payload(_ event: String, turn: String = "turn-1") -> [String: Any] {
        var result: [String: Any] = ["hookEventName": event, "sessionId": "zcode-session", "turnId": turn,
                                      "cwd": "/fixture/project", "mode": "yolo", "traceId": "trace-1",
                                      "timestamp": "2026-11-06T08:00:00.000Z"]
        if event == "UserPromptSubmit" { result["prompt"] = "检查项目" }
        else { result["responseText"] = "检查完成"; result["responsePreview"] = "检查完成"; result["stopHookActive"] = false; result["toolCallCount"] = 2 }
        return result
    }

    func testNativeHooksReachQueueOncePerTurn() async throws {
        let root = try temporary()
        let store = try InboxStore(url: root.appendingPathComponent("state.json"))
        let model = AppModel(store: store, housekeeping: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()),
                             sourceRoots: SourceRoots(home: root, localScope: "local:fixture"))
        func post(_ fields: [String: Any]) async throws -> Int {
            await model.handleHook(HookHTTP.Request(agent: "zcode", event: "", body: try JSONSerialization.data(withJSONObject: fields), path: "/hook"),
                                   directory: root, preview: false, summaryPreview: false)
        }
        let start = payload("UserPromptSubmit")
        let stop = payload("Stop")
        try await assertStatus(403, start, post, "zcode is opt-in like the other hook platforms")
        model.setPlatformEnabled("zcode", true)
        try await assertStatus(201, start, post)
        XCTAssertEqual(store.snapshot.queue.count, 1)
        XCTAssertEqual(store.snapshot.reports.first?.phase, .started)
        XCTAssertEqual(store.snapshot.reports.first?.requirementContext, "检查项目")
        try await assertStatus(200, start, post)
        try await assertStatus(201, stop, post)
        try await assertStatus(200, stop, post)
        let report = try XCTUnwrap(store.snapshot.reports.first { $0.text == "检查完成" })
        XCTAssertEqual(report.agent.source, "zcode")
        XCTAssertEqual(report.nativeID, "hook:turn-1")
        XCTAssertEqual(store.snapshot.agents.first { $0.id == report.agent }?.project, ProjectKey.resolve("/fixture/project")?.key)
        // The same session's next turn is a new turn, not a delivery retry.
        try await assertStatus(201, payload("Stop", turn: "turn-2"), post)
        XCTAssertEqual(store.snapshot.reports.filter { $0.text == "检查完成" }.count, 2)
        model.setPlatformEnabled("zcode", false)
        try await assertStatus(403, payload("Stop", turn: "turn-3"), post)
        // Turning the platform off must not delete its saved voice at the next launch.
        let speaker = AgentIdentity.platformSpeaker("zcode")
        var profile = try XCTUnwrap(store.snapshot.agents.first { $0.id == speaker })
        profile.name = "ZCode speaker"
        try store.save(profile)
        store.flush()
        let reopened = try InboxStore(url: root.appendingPathComponent("state.json"))
        XCTAssertEqual(reopened.snapshot.agents.first { $0.id == speaker }?.name, "ZCode speaker")
    }

    private func assertStatus(_ expected: Int, _ fields: [String: Any], _ post: @MainActor ([String: Any]) async throws -> Int, _ message: String = "", file: StaticString = #filePath, line: UInt = #line) async throws {
        let status = try await post(fields)
        XCTAssertEqual(status, expected, message, file: file, line: line)
    }

    func testOnlyMainSessionTurnsAreAccepted() throws {
        for event in ["SessionStart", "PreToolUse", "PostToolUse", "Notification", "SubagentStop"] {
            XCTAssertNil(try HookPayload.decode(JSONSerialization.data(withJSONObject: payload(event)), agent: "zcode"))
        }
        for agentName in ["zcode-explore", "zcode-workflow", "zcode-expert", "codex"] {
            for event in ["UserPromptSubmit", "Stop"] {
                var child = payload(event); child["agentName"] = agentName
                XCTAssertNil(try HookPayload.decode(JSONSerialization.data(withJSONObject: child), agent: "zcode"), agentName)
            }
        }
        // The documented main-session default identity stays a user turn.
        var main = payload("Stop"); main["agentName"] = "zcode-agent"
        XCTAssertNotNil(try HookPayload.decode(JSONSerialization.data(withJSONObject: main), agent: "zcode"))
        // A stop gate that another hook asked to continue is not a final answer.
        var continued = payload("Stop"); continued["stopHookActive"] = true
        XCTAssertNil(try HookPayload.decode(JSONSerialization.data(withJSONObject: continued), agent: "zcode"))
        var empty = payload("Stop"); empty["responseText"] = " "
        XCTAssertNil(try HookPayload.decode(JSONSerialization.data(withJSONObject: empty), agent: "zcode"))
        // `responsePreview` is the fallback when the full text is absent.
        var preview = payload("Stop"); preview.removeValue(forKey: "responseText")
        XCTAssertEqual(try HookPayload.decode(JSONSerialization.data(withJSONObject: preview), agent: "zcode")?.text, "检查完成")
        for missing in [["turnId"], ["sessionId"]] {
            var incomplete = payload("Stop"); missing.forEach { incomplete.removeValue(forKey: $0) }
            XCTAssertThrowsError(try HookPayload.decode(JSONSerialization.data(withJSONObject: incomplete), agent: "zcode"))
        }
    }

    func testInstallerWritesNestedEventsAndTheEnabledSwitch() throws {
        let root = try temporary()
        let installer = try HookInstaller(home: root, platform: "zcode")
        XCTAssertEqual(installer.settings, root.appendingPathComponent(".zcode/cli/config.json"))
        // Unrelated settings and other hooks survive; the absent switch is turned on.
        let original: [String: Any] = ["permissions": ["allow": true], "hooks": ["timeoutMs": 700, "events": ["Stop": [["hooks": [["type": "process", "command": "/other", "args": ["keep"]]]]]]]]
        try FileManager.default.createDirectory(at: installer.settings.deletingLastPathComponent(), withIntermediateDirectories: true)
        try JSONSerialization.data(withJSONObject: original).write(to: installer.settings)
        try installer.install(forwarder: Data("#!/bin/bash\n".utf8))
        let installed = try Data(contentsOf: installer.settings)
        try installer.install(forwarder: Data("#!/bin/bash\n".utf8))
        XCTAssertEqual(installed, try Data(contentsOf: installer.settings), "reinstall is a no-op")
        XCTAssertTrue(installer.isInstalled())
        let value = try XCTUnwrap(try JSONSerialization.jsonObject(with: installed) as? [String: Any])
        XCTAssertEqual((value["permissions"] as? [String: Any])?.keys.sorted(), ["allow"])
        let hooks = try XCTUnwrap(value["hooks"] as? [String: Any])
        XCTAssertEqual(hooks["enabled"] as? Bool, true)
        XCTAssertEqual(hooks["timeoutMs"] as? Int, 700)
        let events = try XCTUnwrap(hooks["events"] as? [String: [Any]])
        XCTAssertEqual(events.keys.sorted(), ["Stop", "UserPromptSubmit"])
        for event in ["UserPromptSubmit", "Stop"] {
            let groups = try XCTUnwrap(events[event])
            XCTAssertEqual(groups.count, event == "Stop" ? 2 : 1, "the other hook is kept")
            let ours = try XCTUnwrap(groups.lastObjectDictionary())
            let entry = try XCTUnwrap((ours["hooks"] as? [Any])?.firstObjectDictionary())
            XCTAssertEqual(entry["type"] as? String, "process")
            XCTAssertEqual(entry["command"] as? String, installer.script.path)
            XCTAssertEqual(entry["args"] as? [String], ["zcode"])
        }
        // An explicit off is the user's word: nothing is written.
        try installer.uninstall()
        XCTAssertFalse(installer.isInstalled())
        let uninstalled = try XCTUnwrap(try JSONSerialization.jsonObject(with: Data(contentsOf: installer.settings)) as? [String: Any])
        XCTAssertEqual((uninstalled["permissions"] as? [String: Any])?.keys.sorted(), ["allow"])
        let after = try XCTUnwrap(uninstalled["hooks"] as? [String: Any])
        XCTAssertEqual(after["enabled"] as? Bool, true)
        XCTAssertEqual(after["timeoutMs"] as? Int, 700)
        XCTAssertEqual(try XCTUnwrap(after["events"] as? [String: [Any]]).keys.sorted(), ["Stop"], "the other hook's group stays")
    }

    func testInstallerRefusesTheSwitchedOffConfigurationAndMigratesTheLegacyEntry() throws {
        let root = try temporary()
        let installer = try HookInstaller(home: root, platform: "zcode")
        try installer.install(forwarder: Data("#!/bin/bash\n".utf8))
        // The 2026-10-15 installation: a shell `command` entry under `Stop`, switch unset.
        let script = root.appendingPathComponent("Library/Application Support/Sonori/bin/sonori-hook.sh").path
        let legacy: [String: Any] = ["hooks": [["type": "command", "command": "'\(script)' zcode"]]]
        let other: [String: Any] = ["hooks": [["type": "command", "command": "other"]]]
        let original: [String: Any] = ["hooks": ["timeoutMs": 700, "events": ["Stop": [other, legacy]]]]
        try FileManager.default.createDirectory(at: installer.settings.deletingLastPathComponent(), withIntermediateDirectories: true)
        try JSONSerialization.data(withJSONObject: original).write(to: installer.settings)
        XCTAssertTrue(installer.needsUpgrade(), "Stop is present through the legacy entry, UserPromptSubmit is not")
        try installer.install(forwarder: Data("#!/bin/bash\n".utf8))
        let value = try XCTUnwrap(try JSONSerialization.jsonObject(with: Data(contentsOf: installer.settings)) as? [String: Any])
        let hooks = try XCTUnwrap(value["hooks"] as? [String: Any])
        XCTAssertEqual(hooks["enabled"] as? Bool, true)
        let events = try XCTUnwrap(hooks["events"] as? [String: [Any]])
        XCTAssertEqual(events.keys.sorted(), ["Stop", "UserPromptSubmit"])
        XCTAssertFalse(try JSONSerialization.data(withJSONObject: events).contains(Data("' zcode".utf8)), "the legacy shell entry is gone")

        var off: [String: Any] = ["hooks": ["enabled": false]]
        try JSONSerialization.data(withJSONObject: off).write(to: installer.settings)
        XCTAssertThrowsError(try installer.install(forwarder: Data("#!/bin/bash\n".utf8))) { error in
            XCTAssertEqual(error as? HookInstallFailure, .switchedOff)
        }
        off = try XCTUnwrap(try JSONSerialization.jsonObject(with: Data(contentsOf: installer.settings)) as? [String: Any])
        XCTAssertEqual((off["hooks"] as? [String: Any])?.keys.sorted(), ["enabled"], "the switched-off file is untouched")
    }
}

private extension Array {
    func lastObjectDictionary() -> [String: Any]? { last as? [String: Any] }
    func firstObjectDictionary() -> [String: Any]? { first as? [String: Any] }
}
