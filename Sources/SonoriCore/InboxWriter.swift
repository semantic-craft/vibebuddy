import Foundation

/// Commits inbox generations to disk (#136). Implementations own all encoding,
/// hashing and file IO off the MainActor; `submit` never blocks and never throws.
protocol InboxWriting: AnyObject {
    /// Stages the latest snapshot, replacing any uncommitted generation.
    func submit(_ snapshot: InboxSnapshot)
    /// Drains the staged generation synchronously on the writer. Throws when the
    /// commit failed; disk and persistence state keep the previous generation.
    func commitNow() throws
}

/// Serial writer owning the store's `InboxPersistence`. Staged generations are
/// drained by the next `commitNow` (flush timer, quit, sleep, or synchronous
/// persist mode), so a burst collapses into one commit and a crash loses at most
/// the last uncommitted coalescing window.
final class BackgroundInboxWriter: InboxWriting, @unchecked Sendable {
    private let queue = DispatchQueue(label: "sonori.inbox-writer", qos: .utility)
    private let persistence: InboxPersistence
    private let lock = NSLock()
    private var staged: InboxSnapshot?
    private var lastCommitOnMain = false
    private var pendingFailure: Error?
    /// Diagnostic for tests: whether the last commit ran on the main thread.
    var lastCommitRanOnMain: Bool { lock.withLock { lastCommitOnMain } }

    init(persistence: InboxPersistence) { self.persistence = persistence }

    func submit(_ snapshot: InboxSnapshot) {
        lock.withLock { staged = snapshot }
    }

    func commitNow() throws {
        // async + wait, not queue.sync: sync may execute the block inline on the
        // calling thread, and commits must never run on the MainActor.
        let finished = DispatchSemaphore(value: 0)
        queue.async { [self] in
            defer { finished.signal() }
            guard let snapshot = lock.withLock({ () -> InboxSnapshot? in
                let value = staged; staged = nil; return value
            }) else { return }
            do {
                try persistence.save(snapshot)
                lock.withLock { lastCommitOnMain = Thread.isMainThread }
            } catch {
                // Keep the generation staged so a later flush can retry it.
                lock.withLock {
                    pendingFailure = error
                    if staged == nil { staged = snapshot }
                }
            }
        }
        finished.wait()
        let failure = lock.withLock { () -> Error? in
            let value = pendingFailure; pendingFailure = nil; return value
        }
        if let failure { throw failure }
    }
}
