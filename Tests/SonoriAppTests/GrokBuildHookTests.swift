import XCTest
@testable import SonoriApp
@testable import SonoriCore

/// Wire fields from xai-org/grok-build, event.rs (2bdd1d6); no user sessions or credentials.
@MainActor final class GrokBuildHookTests: XCTestCase {
    private func temporary() throws -> URL {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriGrok-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: root) }
        return root
    }
    private func payload(_ event: String, promptID: String = "prompt-1") -> [String: Any] {
        var result: [String: Any] = ["hookEventName": event, "sessionId": "grok-session", "promptId": promptID,
                                    "cwd": "/fixture/project", "workspaceRoot": "/fixture/project",
                                    "timestamp": "2026-10-20T08:00:00.000Z"]
        if event == "user_prompt_submit" { result["prompt"] = "检查项目" }
        else { result["lastAssistantMessage"] = "检查完成"; result["reason"] = "end_turn"; result["stopHookActive"] = false }
        return result
    }

    func testNativeHooksReachQueueOnceAndClaudeCompatibilityKeepsGrokIdentity() async throws {
        let root = try temporary()
        let store = try InboxStore(url: root.appendingPathComponent("state.json"))
        let model = AppModel(store: store, housekeeping: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()),
                             sourceRoots: SourceRoots(home: root, localScope: "local:fixture"))
        func post(_ fields: [String: Any], agent: String = "grok-build") async throws -> Int {
            await model.handleHook(HookHTTP.Request(agent: agent, event: "", body: try JSONSerialization.data(withJSONObject: fields), path: "/hook"),
                                   directory: root, preview: false, summaryPreview: false)
        }
        let start = payload("user_prompt_submit")
        let stop = payload("stop")
        let disabled = try await post(start)
        XCTAssertEqual(disabled, 403)
        model.setPlatformEnabled("grok-build", true)
        try await assertStatus(201, start, post)
        XCTAssertEqual(store.snapshot.queue.count, 1)
        XCTAssertEqual(store.snapshot.reports.first?.phase, .started)
        XCTAssertEqual(store.snapshot.reports.first?.requirementContext, "检查项目")
        try await assertStatus(200, start, post)
        // Grok loads Claude's hook file too. Both deliveries describe the same Grok event.
        let compatibility = try await post(start, agent: "claude-code")
        XCTAssertEqual(compatibility, 200)
        try await assertStatus(201, stop, post)
        try await assertStatus(200, stop, post)
        var aliases = stop
        aliases["hook_event_name"] = "Stop"; aliases["session_id"] = "grok-session"
        let importedStop = try await post(aliases, agent: "claude-code")
        XCTAssertEqual(importedStop, 200)
        XCTAssertEqual(store.snapshot.queue.filter { $0.text == "检查完成" }.count, 1)
        let report = try XCTUnwrap(store.snapshot.reports.first { $0.text == "检查完成" })
        XCTAssertEqual(report.agent.source, "grok-build")
        XCTAssertEqual(store.snapshot.agents.first { $0.id == report.agent }?.project, ProjectKey.resolve("/fixture/project")?.key)
        // A later real turn with identical text must not be mistaken for a delivery retry.
        try await assertStatus(201, payload("stop", promptID: "prompt-2"), post)
        XCTAssertEqual(store.snapshot.reports.filter { $0.text == "检查完成" }.count, 2)
        model.setPlatformEnabled("grok-build", false)
        model.setPlatformEnabled("claude-code", true)
        let offThroughClaude = try await post(payload("stop", promptID: "prompt-3"), agent: "claude-code")
        XCTAssertEqual(offThroughClaude, 403)
        // Restoring this source must not delete its saved voice at the next launch.
        let speaker = AgentIdentity.platformSpeaker("grok-build")
        var profile = try XCTUnwrap(store.snapshot.agents.first { $0.id == speaker })
        profile.name = "Grok speaker"
        try store.save(profile)
        store.flush()
        let reopened = try InboxStore(url: root.appendingPathComponent("state.json"))
        XCTAssertEqual(reopened.snapshot.agents.first { $0.id == speaker }?.name, "Grok speaker")
    }

    private func assertStatus(_ expected: Int, _ fields: [String: Any], _ post: @MainActor ([String: Any], String) async throws -> Int, file: StaticString = #filePath, line: UInt = #line) async throws {
        let status = try await post(fields, "grok-build")
        XCTAssertEqual(status, expected, file: file, line: line)
    }

    func testOnlyTopLevelSuccessfulStopsAndUserPromptsAreAccepted() throws {
        for event in ["stop_failure", "stop_cancelled", "subagent_stop", "notification", "post_tool_use"] {
            XCTAssertNil(try HookPayload.decode(JSONSerialization.data(withJSONObject: payload(event)), agent: "grok-build"))
        }
        var child = payload("user_prompt_submit"); child["subagentType"] = "explorer"
        XCTAssertNil(try HookPayload.decode(JSONSerialization.data(withJSONObject: child), agent: "grok-build"))
        var empty = payload("stop"); empty["lastAssistantMessage"] = " "
        XCTAssertNil(try HookPayload.decode(JSONSerialization.data(withJSONObject: empty), agent: "grok-build"))
        var failed = payload("stop"); failed["reason"] = "max_turns"
        XCTAssertNil(try HookPayload.decode(JSONSerialization.data(withJSONObject: failed), agent: "grok-build"))
        var missingID = payload("stop"); missingID.removeValue(forKey: "promptId")
        let first = try XCTUnwrap(HookPayload.decode(JSONSerialization.data(withJSONObject: missingID), agent: "grok-build"))
        XCTAssertEqual(first.nativeID, try HookPayload.decode(JSONSerialization.data(withJSONObject: missingID), agent: "grok-build")?.nativeID)
        missingID["timestamp"] = "2026-10-20T08:01:00.000Z"
        XCTAssertNotEqual(first.nativeID, try HookPayload.decode(JSONSerialization.data(withJSONObject: missingID), agent: "grok-build")?.nativeID)
        missingID.removeValue(forKey: "timestamp")
        XCTAssertThrowsError(try HookPayload.decode(JSONSerialization.data(withJSONObject: missingID), agent: "grok-build"))
    }

    func testInstallerUsesNativeFileAndKeepsOtherHooksThroughReinstallAndRemoval() throws {
        let root = try temporary()
        let installer = try HookInstaller(home: root, platform: "grok-build")
        XCTAssertEqual(installer.settings, root.appendingPathComponent(".grok/hooks/sonori.json"))
        let other = root.appendingPathComponent(".grok/hooks/other.json")
        try FileManager.default.createDirectory(at: other.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("{\"hooks\":{}}".utf8).write(to: other)
        let original: [String: Any] = ["futureKey": true, "hooks": ["Stop": [["hooks": [["type": "command", "command": "other"]]]]]]
        try JSONSerialization.data(withJSONObject: original).write(to: installer.settings)
        try installer.install(forwarder: Data("#!/bin/bash\n".utf8))
        let installed = try Data(contentsOf: installer.settings)
        try installer.install(forwarder: Data("#!/bin/bash\n".utf8))
        XCTAssertEqual(installed, try Data(contentsOf: installer.settings))
        XCTAssertTrue(installer.isInstalled())
        try installer.uninstall()
        XCTAssertFalse(installer.isInstalled())
        XCTAssertEqual(try JSONSerialization.jsonObject(with: Data(contentsOf: installer.settings)) as? NSObject, original as NSObject)
        XCTAssertEqual(try Data(contentsOf: other), Data("{\"hooks\":{}}".utf8))
        let custom = root.appendingPathComponent("custom-grok")
        let customInstaller = try HookInstaller(home: root, platform: "grok-build", grokHome: custom)
        try customInstaller.install(forwarder: Data("#!/bin/bash\n".utf8))
        XCTAssertTrue(FileManager.default.fileExists(atPath: custom.appendingPathComponent("hooks/sonori.json").path))
        XCTAssertFalse(installer.isInstalled(), "the default home remains uninstalled")
    }
}
