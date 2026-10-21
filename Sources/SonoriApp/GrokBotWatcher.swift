import CoreServices
import Foundation
import SonoriCore

/// Watches Grok Bot's client cache folder with FSEvents (no timer polling) while the platform is
/// on. On each change it re-reads only the files whose modification date moved, on its own
/// queue, and hands new turns to `deliver` on the main actor. Positions and dates live in memory
/// only; nothing is written, and the client's secrets and other slices are never opened.
final class GrokBotWatcher: @unchecked Sendable {
    let directory: URL
    private let queue = DispatchQueue(label: "sonori.grok-bot-watcher", qos: .utility)
    private let deliver: @MainActor @Sendable ([HookCompletion]) async -> Void
    // Queue-confined state.
    private var feed: GrokBotFeed
    private var stamps: [String: Date] = [:]
    private var rosters: [String: [String: String]] = [:]
    private var stream: FSEventStreamRef?

    init(directory: URL, since: Date = .now, deliver: @escaping @MainActor @Sendable ([HookCompletion]) async -> Void) {
        self.directory = directory; feed = GrokBotFeed(since: since); self.deliver = deliver
    }
    deinit { if let stream { FSEventStreamStop(stream); FSEventStreamInvalidate(stream); FSEventStreamRelease(stream) } }

    func start() {
        queue.async { [self] in
            guard stream == nil else { return }
            var context = FSEventStreamContext(version: 0, info: Unmanaged.passUnretained(self).toOpaque(), retain: nil, release: nil, copyDescription: nil)
            let callback: FSEventStreamCallback = { _, info, _, _, _, _ in
                guard let info else { return }
                Unmanaged<GrokBotWatcher>.fromOpaque(info).takeUnretainedValue().scanOnQueue()
            }
            let paths = [directory.path] as CFArray
            guard let created = FSEventStreamCreate(nil, callback, &context, paths, FSEventStreamEventId(kFSEventStreamEventIdSinceNow), 0.3,
                                                    FSEventStreamCreateFlags(kFSEventStreamCreateFlagNoDefer)) else { return }
            stream = created
            FSEventStreamSetDispatchQueue(created, queue)
            FSEventStreamStart(created)
            scanOnQueue()
        }
    }
    /// Stops watching; call before dropping the last reference.
    func stop() {
        queue.sync {
            guard let stream else { return }
            FSEventStreamStop(stream); FSEventStreamInvalidate(stream); FSEventStreamRelease(stream)
            self.stream = nil
        }
    }
    /// One pass over the folder now (tests, and the first look when watching begins).
    func scan() async {
        let completions = await withCheckedContinuation { continuation in queue.async { [self] in continuation.resume(returning: collect()) } }
        if !completions.isEmpty { await deliver(completions) }
    }

    private func scanOnQueue() {
        let completions = collect()
        guard !completions.isEmpty else { return }
        let deliver = deliver
        Task { @MainActor in await deliver(completions) }
    }
    /// New turns from the files that changed since the last look, oldest first.
    private func collect() -> [HookCompletion] {
        let keys: [URLResourceKey] = [.contentModificationDateKey, .isRegularFileKey, .isSymbolicLinkKey]
        guard let files = try? FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: keys) else { return [] }
        var changed: [(URL, GrokBotCache.Blob)] = []
        for url in files {
            guard let blob = GrokBotCache.classify(url.lastPathComponent),
                  let info = try? url.resourceValues(forKeys: Set(keys)), info.isRegularFile == true, info.isSymbolicLink != true,
                  let date = info.contentModificationDate, stamps[url.lastPathComponent] != date else { continue }
            stamps[url.lastPathComponent] = date
            changed.append((url, blob))
        }
        // Rosters first, so a bot created this pass already has its name.
        for (url, blob) in changed {
            guard case .roster(let account) = blob, let data = Self.read(url) else { continue }
            rosters[account] = GrokBotCache.directBots(data)
        }
        var completions: [HookCompletion] = []
        for (url, blob) in changed {
            guard case .transcript(let account, let bot) = blob, let name = rosters[account]?[bot], let data = Self.read(url) else { continue }
            completions += feed.completions(bot: bot, name: name, data: data)
        }
        return completions.sorted { $0.occurredAt < $1.occurredAt }
    }
    private static func read(_ url: URL) -> Data? {
        guard let handle = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? handle.close() }
        guard let data = try? handle.read(upToCount: GrokBotCache.maximumBytes + 1), data.count <= GrokBotCache.maximumBytes else { return nil }
        return data
    }
}

@MainActor extension AppModel {
    /// Watches while Grok Bot is on; switching it off stops the watcher and forgets its positions,
    /// so switching back on starts from that moment.
    func syncGrokBotWatcher(enabled: Bool) {
        if enabled, grokBotWatcher == nil {
            let watcher = GrokBotWatcher(directory: GrokBotCache.directory(home: sourceRoots.home)) { [weak self] completions in
                await self?.receiveGrokBot(completions)
            }
            grokBotWatcher = watcher
            watcher.start()
        } else if !enabled, let watcher = grokBotWatcher {
            watcher.stop()
            grokBotWatcher = nil
        }
    }
    func receiveGrokBot(_ completions: [HookCompletion]) async {
        for completion in completions {
            do {
                if case .received = try await HookIngest.receive(completion, in: store, roots: sourceRoots) { notice = "已收到 Grok Bot 回报。" }
            } catch { hookStatus = "Grok Bot 回报未接收：身份或存储检查失败" }
        }
    }
}
