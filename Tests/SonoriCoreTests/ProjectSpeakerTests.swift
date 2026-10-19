import XCTest
@testable import SonoriCore

/// #176: Codex sessions are voiced per platform × project.
@MainActor final class ProjectSpeakerTests: XCTestCase {
    private let roots = SourceRoots(home: URL(fileURLWithPath: "/fixture"), localScope: "local:fixture")
    private var folder: URL!

    override func setUpWithError() throws {
        folder = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriProjects-\(UUID())").resolvingSymlinksInPath()
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        addTeardownBlock { [folder] in try? FileManager.default.removeItem(at: folder!) }
    }

    private func directory(_ path: String) throws -> URL {
        let url = folder.appendingPathComponent(path)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }
    private func write(_ text: String, to path: String) throws {
        let url = folder.appendingPathComponent(path)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url)
    }
    /// A main checkout with `origin`, a linked worktree, and a separate clone of the same remote.
    private func repositories() throws {
        try write("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@github.com:Acme/App.git\n", to: "main/.git/config")
        try directory("main/Sources/Deep")
        try write("../..\n", to: "main/.git/worktrees/feature/commondir")
        try write("gitdir: \(folder.path)/main/.git/worktrees/feature\n", to: "linked/.git")
        try write("[remote \"origin\"]\n  url = https://someone@github.com/acme/App\n", to: "clones/task-1/.git/config")
        try write("[core]\n", to: "local-only/.git/config")
        try directory("plain/notes")
    }

    func testWorktreesClonesAndSubdirectoriesShareOneProject() throws {
        try repositories()
        let main = try XCTUnwrap(ProjectKey.resolve(folder.path + "/main"))
        XCTAssertEqual(main, ProjectKey(key: "remote:github.com/Acme/App", name: "App"))
        XCTAssertEqual(ProjectKey.resolve(folder.path + "/main/Sources/Deep"), main)
        XCTAssertEqual(ProjectKey.resolve(folder.path + "/linked"), main, "a git worktree folds into its main checkout")
        XCTAssertEqual(ProjectKey.resolve(folder.path + "/clones/task-1")?.key, "remote:github.com/acme/App", "host is case-insensitive, path is not")
        XCTAssertEqual(ProjectKey.resolve(folder.path + "/local-only"), ProjectKey(key: "path:" + folder.path + "/local-only", name: "local-only"))
        XCTAssertEqual(ProjectKey.resolve(folder.path + "/plain/notes")?.name, "notes")
        XCTAssertNil(ProjectKey.resolve("relative/path"))
        XCTAssertEqual(ProjectKey.normalizedRemote("ssh://git@github.com/Acme/App.git/"), "github.com/Acme/App")
    }

    private func completion(session: String, turn: String, cwd: String?) throws -> HookCompletion {
        var fields: [String: Any] = ["hook_event_name": "Stop", "session_id": session, "turn_id": turn,
                                     "last_assistant_message": "Done \(turn)", "timestamp": "2026-10-19T00:00:00Z"]
        fields["cwd"] = cwd
        return try XCTUnwrap(HookPayload.decode(JSONSerialization.data(withJSONObject: fields), agent: "codex"))
    }

    func testTwoProjectsGetTwoSpeakersWithDifferentVoicesAndSessionsStayPut() throws {
        try repositories()
        let store = try InboxStore(url: folder.appendingPathComponent("inbox.json"))
        store.availableVoices = { ["voice-b", "voice-c"].map { VoiceProfile(voiceID: $0, language: store.defaultVoice.language) } }
        try HookIngest.receive(completion(session: "s1", turn: "t1", cwd: folder.path + "/main"), in: store, roots: roots, silent: true)
        try HookIngest.receive(completion(session: "s2", turn: "t2", cwd: folder.path + "/linked"), in: store, roots: roots, silent: true)
        try HookIngest.receive(completion(session: "s3", turn: "t3", cwd: folder.path + "/plain/notes"), in: store, roots: roots, silent: true)
        try HookIngest.receive(completion(session: "s4", turn: "t4", cwd: nil), in: store, roots: roots, silent: true)
        // s1 later works in another repository; it keeps its first project.
        try HookIngest.receive(completion(session: "s1", turn: "t5", cwd: folder.path + "/plain/notes"), in: store, roots: roots, silent: true)

        let app = AgentIdentity.projectSpeaker("codex", project: "remote:github.com/Acme/App")
        let notes = AgentIdentity.projectSpeaker("codex", project: "path:" + folder.path + "/plain/notes")
        func session(_ id: String) throws -> AgentIdentity {
            try XCTUnwrap(store.snapshot.agents.first { $0.id.source == "codex" && $0.id.stableAgentID == id }).id
        }
        XCTAssertEqual(try store.speaker(of: session("s1")), app)
        XCTAssertEqual(try store.speaker(of: session("s2")), app, "worktree session joins the main project")
        XCTAssertEqual(try store.speaker(of: session("s3")), notes)
        XCTAssertEqual(try store.speaker(of: session("s4")), .platformSpeaker("codex"), "no cwd stays with the platform speaker")
        XCTAssertEqual(store.snapshot.agents.first { $0.id == app }?.name, "Codex · App")
        XCTAssertEqual(Set(store.mergedSessions(of: app).map(\.id.stableAgentID)), ["s1", "s2"])

        let voices = try [session("s1"), session("s3"), session("s4")].map { id in
            store.resolvedProfile(try XCTUnwrap(store.snapshot.agents.first { $0.id == id })).voice.voiceID
        }
        XCTAssertEqual(Set(voices).count, 3, "each project and the platform speaker sound different: \(voices)")

        // A voice chosen on the project speaker reaches its sessions, not the other project.
        try store.assignVoice(LineupVoice(provider: "system", voiceID: "picked", name: "Picked", language: store.defaultVoice.language), to: session("s2"))
        XCTAssertEqual(store.resolvedProfile(try XCTUnwrap(store.snapshot.agents.first { $0.id == (try session("s1")) })).voice.voiceID, "picked")
        XCTAssertNotEqual(store.resolvedProfile(try XCTUnwrap(store.snapshot.agents.first { $0.id == (try session("s3")) })).voice.voiceID, "picked")

        let reopened = try InboxStore(url: folder.appendingPathComponent("inbox.json"))
        XCTAssertEqual(try reopened.speaker(of: session("s2")), app, "project survives restart")
    }

    func testUneditedProjectSpeakerLeavesWithItsLastSession() throws {
        try repositories()
        let store = try InboxStore(url: folder.appendingPathComponent("inbox.json"))
        try HookIngest.receive(completion(session: "old", turn: "t1", cwd: folder.path + "/main"), in: store, roots: roots, silent: true)
        try HookIngest.receive(completion(session: "kept", turn: "t2", cwd: folder.path + "/plain/notes"), in: store, roots: roots, silent: true)
        let notes = AgentIdentity.projectSpeaker("codex", project: "path:" + folder.path + "/plain/notes")
        var renamed = try XCTUnwrap(store.snapshot.agents.first { $0.id == notes })
        renamed.name = "笔记"; try store.save(renamed)

        try store.cleanUpSessions(now: Date().addingTimeInterval(31 * 86_400))
        XCTAssertFalse(store.snapshot.agents.contains { $0.id.source == "codex" && $0.id.usesPlatformSpeaker }, "both idle sessions removed")
        XCTAssertFalse(store.snapshot.agents.contains { $0.id == .projectSpeaker("codex", project: "remote:github.com/Acme/App") })
        XCTAssertTrue(store.snapshot.agents.contains { $0.id == notes }, "an edited project speaker stays")
        XCTAssertTrue(store.snapshot.agents.contains { $0.id == .platformSpeaker("codex") })
    }

    /// #177: Claude Code `Stop` payloads (shape from the hooks reference) join project speakers too.
    func testClaudeCodeSessionsFollowTheirRepositoryIncludingClaudeWorktrees() throws {
        try repositories()
        try write("../..\n", to: "main/.git/worktrees/bold-oak/commondir")
        try write("gitdir: \(folder.path)/main/.git/worktrees/bold-oak\n", to: "main/.claude/worktrees/bold-oak/.git")
        let store = try InboxStore(url: folder.appendingPathComponent("inbox.json"))
        try store.update { var prefs = $0.sourcePreferences ?? SourcePreferences(); prefs.setEnabled(platform: "claude-code", true); $0.sourcePreferences = prefs }
        func stop(_ session: String, _ text: String, cwd: String) throws -> HookCompletion {
            let fields: [String: Any] = ["session_id": session, "transcript_path": "/fixture/\(session).jsonl", "cwd": cwd,
                                         "permission_mode": "default", "hook_event_name": "Stop", "stop_hook_active": false,
                                         "last_assistant_message": text, "background_tasks": [], "session_crons": []]
            return try XCTUnwrap(HookPayload.decode(JSONSerialization.data(withJSONObject: fields), agent: "claude-code"))
        }
        try HookIngest.receive(stop("c1", "first", cwd: folder.path + "/main/.claude/worktrees/bold-oak"), in: store, roots: roots, silent: true)
        try HookIngest.receive(stop("c2", "second", cwd: folder.path + "/main/Sources"), in: store, roots: roots, silent: true)
        try HookIngest.receive(stop("c3", "third", cwd: folder.path + "/plain/notes"), in: store, roots: roots, silent: true)
        // c1 later cd's into another repository; it keeps its first project.
        try HookIngest.receive(stop("c1", "later", cwd: folder.path + "/plain/notes"), in: store, roots: roots, silent: true)
        try HookIngest.receive(completion(session: "x1", turn: "t1", cwd: folder.path + "/main"), in: store, roots: roots, silent: true)

        func speaker(_ source: String, _ session: String) throws -> AgentIdentity {
            store.speaker(of: try XCTUnwrap(store.snapshot.agents.first { $0.id.source == source && $0.id.stableAgentID == session }).id)
        }
        let app = AgentIdentity.projectSpeaker("claude-code", project: "remote:github.com/Acme/App")
        XCTAssertEqual(try speaker("claude-code", "c1"), app, "a .claude/worktrees session joins the main project")
        XCTAssertEqual(try speaker("claude-code", "c2"), app)
        XCTAssertEqual(try speaker("claude-code", "c3"), .projectSpeaker("claude-code", project: "path:" + folder.path + "/plain/notes"))
        XCTAssertEqual(store.snapshot.agents.first { $0.id == app }?.name, "Claude Code · App")
        XCTAssertEqual(try speaker("codex", "x1"), .projectSpeaker("codex", project: "remote:github.com/Acme/App"), "platforms are not merged")
        XCTAssertEqual(store.snapshot.reports.filter { $0.agent.source == "claude-code" }.count, 4)
    }
}
