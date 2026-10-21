import CoreServices
import Darwin
import Foundation
import SonoriCore

/// Follows Herdr's agents over its local socket while the platform is on (#283). One
/// connection subscribes to pane lifecycle events; each pane running an agent Sonori speaks for
/// gets its own `pane.agent_status_changed` subscription, as Herdr requires a pane per status
/// subscription. Any lifecycle event triggers one `agent.list` read to pick up new panes and
/// drop gone ones. While Herdr is not running, FSEvents on the socket's folder waits for it;
/// nothing polls. Herdr is never written to: only `events.subscribe` and `agent.list` are sent.
final class HerdrWatcher: @unchecked Sendable {
    let socket: URL
    private let queue = DispatchQueue(label: "sonori.herdr-watcher", qos: .utility)
    private let deliver: @MainActor @Sendable ([HookCompletion]) async -> Void
    // Queue-confined state.
    private var feed = HerdrFeed()
    private var lifecycle: HerdrConnection?
    private var statuses: [String: HerdrConnection] = [:]
    private var listing: HerdrConnection?
    private var relist = false
    private var folderStream: FSEventStreamRef?
    private var running = false
    private var requests = 0

    init(socket: URL, deliver: @escaping @MainActor @Sendable ([HookCompletion]) async -> Void) {
        self.socket = socket; self.deliver = deliver
    }
    static func defaultSocket(home: URL) -> URL { home.appendingPathComponent(".config/herdr/herdr.sock") }

    func start() { queue.async { [self] in running = true; connect() } }
    /// Stops watching and closes every connection; call before dropping the last reference.
    func stop() {
        queue.sync {
            running = false
            closeAll()
            stopFolderWatch()
        }
    }
    /// Panes currently followed (tests).
    func followedPanes() async -> Set<String> {
        await withCheckedContinuation { continuation in queue.async { [self] in continuation.resume(returning: feed.followed) } }
    }

    private func nextID(_ kind: String) -> String { requests += 1; return "sonori-\(kind)-\(requests)" }

    private func connect() {
        guard running, lifecycle == nil else { return }
        let id = nextID("lifecycle")
        let subscriptions = ["pane.created", "pane.closed", "pane.exited", "pane.agent_detected"].map { ["type": $0] }
        guard let connection = HerdrConnection(path: socket.path, queue: queue, onLine: { [weak self] line in self?.lifecycleLine(line, id: id) },
                                               onClose: { [weak self] in self?.lost() }) else { return startFolderWatch() }
        stopFolderWatch()
        lifecycle = connection
        connection.send(["id": id, "method": "events.subscribe", "params": ["subscriptions": subscriptions]])
    }
    private func lifecycleLine(_ line: [String: Any], id: String) {
        if line["error"] != nil { return lost() }
        // The acknowledgement and every later event both mean: look again at which agents run.
        list()
    }
    /// Herdr went away (or dropped events): forget everything and wait for it to come back.
    /// Reconnecting re-seeds from the current state, so nothing missed is replayed.
    private func lost() {
        closeAll()
        // One attempt now; if Herdr is not there, the folder watch waits for its socket.
        connect()
    }
    private func closeAll() {
        lifecycle?.cancel(); lifecycle = nil
        listing?.cancel(); listing = nil
        statuses.values.forEach { $0.cancel() }; statuses = [:]
        feed = HerdrFeed()
    }

    /// One `agent.list` at a time; a request while one is out runs once it returns.
    private func list() {
        guard listing == nil else { relist = true; return }
        let id = nextID("list")
        guard let connection = HerdrConnection(path: socket.path, queue: queue, onLine: { [weak self] line in self?.listed(line) },
                                               onClose: { [weak self] in self?.listDone() }) else { return }
        listing = connection
        connection.send(["id": id, "method": "agent.list", "params": [String: Any]()])
    }
    private func listDone() {
        listing?.cancel(); listing = nil
        if relist { relist = false; list() }
    }
    private func listed(_ line: [String: Any]) {
        defer { listDone() }
        guard lifecycle != nil, let agents = (line["result"] as? [String: Any])?["agents"] as? [[String: Any]] else { return }
        var present: Set<String> = []
        for agent in agents {
            guard let pane = agent["pane_id"] as? String, let label = agent["agent"] as? String, HerdrFeed.speaks(label) else { continue }
            present.insert(pane)
            guard statuses[pane] == nil else { continue }
            feed.seed(pane: pane, agent: label, display: agent["display_agent"] as? String,
                      status: HerdrFeed.Status(rawValue: agent["agent_status"] as? String ?? "") ?? .unknown,
                      cwd: agent["foreground_cwd"] as? String ?? agent["cwd"] as? String,
                      terminal: agent["terminal_id"] as? String ?? pane)
            follow(pane)
        }
        for pane in Set(statuses.keys).subtracting(present) { statuses.removeValue(forKey: pane)?.cancel() }
        feed.retain(panes: present.intersection(statuses.keys))
    }
    private func follow(_ pane: String) {
        let id = nextID("status")
        guard let connection = HerdrConnection(path: socket.path, queue: queue, onLine: { [weak self] line in self?.statusLine(line, pane: pane) },
                                               onClose: { [weak self] in self?.unfollow(pane) }) else { return feed.forget(pane: pane) }
        statuses[pane] = connection
        connection.send(["id": id, "method": "events.subscribe",
                         "params": ["subscriptions": [["type": "pane.agent_status_changed", "pane_id": pane]]]])
    }
    /// A closed pane leaves for good. A subscription that fell behind (`events_lost`) is picked
    /// up again, re-seeded; any other failure waits for the next lifecycle event.
    private func unfollow(_ pane: String, resume: Bool = false) {
        statuses.removeValue(forKey: pane)?.cancel()
        feed.forget(pane: pane)
        if resume, lifecycle != nil { list() }
    }
    private func statusLine(_ line: [String: Any], pane: String) {
        if let error = line["error"] as? [String: Any] { return unfollow(pane, resume: error["code"] as? String == "events_lost") }
        guard line["event"] as? String == "pane.agent_status_changed", let data = line["data"] as? [String: Any],
              let status = (data["agent_status"] as? String).flatMap(HerdrFeed.Status.init(rawValue:)) else { return }
        if let label = data["agent"] as? String, !HerdrFeed.speaks(label) {
            // A natively hooked agent took over the pane.
            statuses.removeValue(forKey: pane)?.cancel(); feed.forget(pane: pane); return
        }
        guard let completion = feed.update(pane: pane, status: status) else { return }
        let deliver = deliver
        Task { @MainActor in await deliver([completion]) }
    }

    private func startFolderWatch() {
        guard running, folderStream == nil else { return }
        let folder = socket.deletingLastPathComponent()
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var context = FSEventStreamContext(version: 0, info: Unmanaged.passUnretained(self).toOpaque(), retain: nil, release: nil, copyDescription: nil)
        let callback: FSEventStreamCallback = { _, info, _, _, _, _ in
            guard let info else { return }
            let watcher = Unmanaged<HerdrWatcher>.fromOpaque(info).takeUnretainedValue()
            if FileManager.default.fileExists(atPath: watcher.socket.path) { watcher.connect() }
        }
        guard let stream = FSEventStreamCreate(nil, callback, &context, [folder.path] as CFArray, FSEventStreamEventId(kFSEventStreamEventIdSinceNow), 0.5,
                                               FSEventStreamCreateFlags(kFSEventStreamCreateFlagNoDefer)) else { return }
        folderStream = stream
        FSEventStreamSetDispatchQueue(stream, queue)
        FSEventStreamStart(stream)
    }
    private func stopFolderWatch() {
        guard let stream = folderStream else { return }
        FSEventStreamStop(stream); FSEventStreamInvalidate(stream); FSEventStreamRelease(stream)
        folderStream = nil
    }
}

/// One newline-delimited JSON connection to a Unix socket, read on `queue`.
final class HerdrConnection {
    static let maximumLine = 1024 * 1024
    private let descriptor: Int32
    private let source: DispatchSourceRead
    private var buffer = Data()
    private var closed = false
    private let onLine: ([String: Any]) -> Void
    private let onClose: () -> Void

    init?(path: String, queue: DispatchQueue, onLine: @escaping ([String: Any]) -> Void, onClose: @escaping () -> Void) {
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        let bytes = Array(path.utf8)
        guard bytes.count < MemoryLayout.size(ofValue: address.sun_path) else { return nil }
        withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: bytes) }
        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { return nil }
        var noSigPipe: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &noSigPipe, socklen_t(MemoryLayout<Int32>.size))
        let connected = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { Darwin.connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size)) }
        }
        guard connected == 0 else { close(fd); return nil }
        descriptor = fd; self.onLine = onLine; self.onClose = onClose
        source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: queue)
        source.setEventHandler { [weak self] in self?.readAvailable() }
        source.setCancelHandler { close(fd) }
        source.resume()
    }
    deinit { cancel() }

    func send(_ object: [String: Any]) {
        guard !closed, var data = try? JSONSerialization.data(withJSONObject: object) else { return }
        data.append(0x0A)
        let written = data.withUnsafeBytes { write(descriptor, $0.baseAddress, $0.count) }
        if written != data.count { finish() }
    }
    func cancel() {
        guard !closed else { return }
        closed = true
        source.cancel()
    }
    private func finish() {
        guard !closed else { return }
        cancel()
        onClose()
    }
    private func readAvailable() {
        var chunk = [UInt8](repeating: 0, count: 64 * 1024)
        let count = read(descriptor, &chunk, chunk.count)
        guard count > 0 else { return finish() }
        buffer.append(contentsOf: chunk[0..<count])
        while !closed, let end = buffer.firstIndex(of: 0x0A) {
            let line = buffer[buffer.startIndex..<end]
            buffer.removeSubrange(buffer.startIndex...end)
            if let object = try? JSONSerialization.jsonObject(with: line) as? [String: Any] { onLine(object) }
        }
        if buffer.count > Self.maximumLine { finish() }
    }
}

@MainActor extension AppModel {
    /// Follows Herdr while it is on; switching it off closes every connection, so switching back
    /// on starts from the agents' state at that moment.
    func syncHerdrWatcher(enabled: Bool) {
        if enabled, herdrWatcher == nil {
            let watcher = HerdrWatcher(socket: HerdrWatcher.defaultSocket(home: sourceRoots.home)) { [weak self] completions in
                await self?.receiveHerdr(completions)
            }
            herdrWatcher = watcher
            watcher.start()
        } else if !enabled, let watcher = herdrWatcher {
            watcher.stop()
            herdrWatcher = nil
        }
    }
    func receiveHerdr(_ completions: [HookCompletion]) async {
        for completion in completions {
            do {
                if case .received = try await HookIngest.receive(completion, in: store, roots: sourceRoots) { notice = "已收到 Herdr 回报。" }
            } catch { hookStatus = "Herdr 回报未接收：身份或存储检查失败" }
        }
    }
}
