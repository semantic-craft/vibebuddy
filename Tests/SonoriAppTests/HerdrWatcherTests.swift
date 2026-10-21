import Darwin
import XCTest
@testable import SonoriApp
@testable import SonoriCore

/// A stand-in Herdr server speaking the socket protocol of Herdr 0.9 (newline-delimited JSON):
/// `events.subscribe` acknowledges and keeps the connection for pushed events; `agent.list`
/// answers once.
private final class FakeHerdr: @unchecked Sendable {
    let path: String
    private let listener: Int32
    private let lock = NSLock()
    private var agents: [[String: Any]] = []
    private var statusClients: [String: Int32] = [:]
    private var lifecycleClients: [Int32] = []
    private(set) var statusSubscriptions: [String] = []

    init(agents: [[String: Any]]) throws {
        path = "/tmp/sonori-herdr-\(UUID().uuidString.prefix(8)).sock"
        self.agents = agents
        listener = socket(AF_UNIX, SOCK_STREAM, 0)
        var address = sockaddr_un(); address.sun_family = sa_family_t(AF_UNIX)
        withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: Array(path.utf8)) }
        let bound = withUnsafePointer(to: &address) { $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(listener, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) } }
        guard bound == 0, listen(listener, 16) == 0 else { throw XCTSkip("cannot bind a Unix socket here") }
        Thread.detachNewThread { [self] in
            while true {
                let client = accept(listener, nil, nil)
                guard client >= 0 else { return }
                Thread.detachNewThread { [self] in serve(client) }
            }
        }
    }
    func shutdown() { close(listener); unlink(path) }

    func setAgents(_ list: [[String: Any]]) { lock.withLock { agents = list } }
    func push(pane: String, status: String, agent: String) {
        let fd = lock.withLock { statusClients[pane] }
        guard let fd else { return }
        send(["event": "pane.agent_status_changed",
              "data": ["pane_id": pane, "workspace_id": "w1", "agent_status": status, "agent": agent, "state_labels": [String: String]()]], to: fd)
    }
    func lifecycle(_ event: String, pane: String) {
        for fd in lock.withLock({ lifecycleClients }) { send(["event": event, "data": ["type": event.replacingOccurrences(of: ".", with: "_"), "pane_id": pane, "workspace_id": "w1"]], to: fd) }
    }
    func subscribed(_ pane: String) -> Bool { lock.withLock { statusClients[pane] != nil } }

    private func serve(_ fd: Int32) {
        var buffer = Data()
        var chunk = [UInt8](repeating: 0, count: 4096)
        while true {
            let count = read(fd, &chunk, chunk.count)
            guard count > 0 else { return }
            buffer.append(contentsOf: chunk[0..<count])
            while let end = buffer.firstIndex(of: 0x0A) {
                let line = buffer[buffer.startIndex..<end]; buffer.removeSubrange(buffer.startIndex...end)
                guard let request = try? JSONSerialization.jsonObject(with: line) as? [String: Any], let id = request["id"] as? String else { continue }
                switch request["method"] as? String {
                case "agent.list":
                    send(["id": id, "result": ["type": "agent_list", "agents": lock.withLock { agents }]], to: fd)
                case "events.subscribe":
                    let entries = ((request["params"] as? [String: Any])?["subscriptions"] as? [[String: Any]]) ?? []
                    lock.withLock {
                        if let pane = entries.first(where: { $0["type"] as? String == "pane.agent_status_changed" })?["pane_id"] as? String {
                            statusClients[pane] = fd; statusSubscriptions.append(pane)
                        } else { lifecycleClients.append(fd) }
                    }
                    send(["id": id, "result": ["type": "subscription_started"]], to: fd)
                default:
                    send(["id": id, "error": ["code": "unknown_method", "message": "unexpected"]], to: fd)
                }
            }
        }
    }
    private func send(_ object: [String: Any], to fd: Int32) {
        guard var data = try? JSONSerialization.data(withJSONObject: object) else { return }
        data.append(0x0A)
        _ = data.withUnsafeBytes { write(fd, $0.baseAddress, $0.count) }
    }
}

@MainActor final class HerdrWatcherTests: XCTestCase {
    private func eventually(_ what: String, _ condition: () async -> Bool) async throws {
        for _ in 0..<200 { if await condition() { return }; try await Task.sleep(for: .milliseconds(20)) }
        XCTFail("timed out waiting for \(what)")
    }
    private func agent(_ label: String, pane: String, status: String, cwd: String) -> [String: Any] {
        ["agent": label, "pane_id": pane, "agent_status": status, "cwd": cwd, "terminal_id": "term-" + pane, "workspace_id": "w1"]
    }

    func testSpeaksStatesOfAgentsWithoutTheirOwnHookOneSpeakerPerAgentAndProject() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriHerdr-\(UUID())")
        let project = root.appendingPathComponent("garden")
        try FileManager.default.createDirectory(at: project, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("state.json"))
        try store.update { $0.automatic = true }
        let model = AppModel(store: store, housekeeping: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()),
                             sourceRoots: SourceRoots(home: root, localScope: "local:fixture"))
        XCTAssertNil(model.herdrWatcher, "off until the user opts in")
        model.setPlatformEnabled(HerdrFeed.source, true)
        XCTAssertNotNil(model.herdrWatcher)

        let herdr = try FakeHerdr(agents: [agent("pi", pane: "w1:p1", status: "working", cwd: project.path),
                                           agent("claude", pane: "w1:p2", status: "working", cwd: project.path),
                                           agent("opencode", pane: "w1:p3", status: "idle", cwd: project.path)])
        defer { herdr.shutdown() }
        let watcher = HerdrWatcher(socket: URL(fileURLWithPath: herdr.path)) { await model.receiveHerdr($0) }
        watcher.start()
        defer { watcher.stop() }
        try await eventually("both panes followed") { herdr.subscribed("w1:p1") && herdr.subscribed("w1:p3") }
        XCTAssertFalse(herdr.statusSubscriptions.contains("w1:p2"), "Claude Code is spoken by its own hook")
        XCTAssertTrue(store.snapshot.reports.isEmpty, "what was under way before watching began is not replayed")

        // Pi was already working: its finish is spoken.
        herdr.push(pane: "w1:p1", status: "done", agent: "pi")
        try await eventually("Pi's finish") { store.snapshot.reports.count == 1 }
        // OpenCode: a start, a wait, the resumed turn (silent), the finish, and the user viewing it (silent).
        for status in ["working", "blocked", "working", "done", "idle"] { herdr.push(pane: "w1:p3", status: status, agent: "opencode") }
        try await eventually("OpenCode's turn") { store.snapshot.reports.count == 4 }
        try await Task.sleep(for: .milliseconds(200))
        XCTAssertEqual(store.snapshot.reports.count, 4)
        let open = store.snapshot.reports.filter { $0.agent.source == HerdrFeed.source && store.speaker(of: $0.agent) == .projectSpeaker(HerdrFeed.source, project: "opencode|path:" + project.resolvingSymlinksInPath().path) }
        XCTAssertEqual(open.map { $0.phase ?? .finished }, [.started, .finished, .finished])
        XCTAssertEqual(open.map(\.text).suffix(2), ["在等你确认。", "完成了。"])

        // Two agents in one project are two speakers, each named for agent and project.
        let speakers = Set(store.snapshot.reports.map { store.speaker(of: $0.agent) })
        XCTAssertEqual(speakers.count, 2)
        XCTAssertTrue(store.snapshot.agents.contains { $0.name == "Herdr · Pi · garden" })
        // The finish and the wait are fixed lines read as is: no summary model.
        let queued = store.snapshot.queue.filter { $0.phase != .started }
        XCTAssertFalse(queued.isEmpty)
        // The fixed lines follow the voice's language; the fixture voice here is Japanese.
        let lines = Set(HerdrFeed.lines.values.flatMap(\.values))
        XCTAssertTrue(queued.allSatisfy { lines.contains($0.preparedText ?? "") && $0.reading?.summary != true })

        // A pane that starts running an agent later is picked up from the lifecycle stream.
        herdr.setAgents([agent("pi", pane: "w1:p1", status: "idle", cwd: project.path), agent("kimi", pane: "w1:p4", status: "idle", cwd: project.path)])
        herdr.lifecycle("pane.agent_detected", pane: "w1:p4")
        try await eventually("Kimi followed") { herdr.subscribed("w1:p4") }
        try await eventually("closed OpenCode pane dropped") { await watcher.followedPanes() == ["w1:p1", "w1:p4"] }
        herdr.push(pane: "w1:p4", status: "working", agent: "kimi")
        try await eventually("Kimi's start") { store.snapshot.reports.contains { $0.agent.source == HerdrFeed.source && $0.phase == .started && store.speaker(of: $0.agent) != store.speaker(of: open[0].agent) } }

        model.setPlatformEnabled(HerdrFeed.source, false)
        XCTAssertNil(model.herdrWatcher)
    }
}
