import Foundation

/// Commits inbox generations to disk (#136). Implementations own all encoding,
/// hashing and file IO off the MainActor; `submit` never blocks and never throws.
protocol InboxWriting: AnyObject {
    /// Stages the latest snapshot, replacing any uncommitted generation.
    func submit(_ snapshot: InboxSnapshot)
    /// Drains the staged generation on the writer and waits for it. Throws when
    /// the commit failed; disk and persistence state keep the previous generation.
    /// Only quit, system sleep, synchronous persist mode (`persistDelay == 0`)
    /// and load-time migration wait like this.
    func commitNow() throws
    /// Drains the staged generation on the writer without blocking the caller
    /// (the cooperative coalescing window). `completion` runs on the writer with
    /// the failure description, or nil on success; a failed generation stays
    /// staged for the next commit.
    func commitInBackground(_ completion: @escaping @Sendable (String?) -> Void)
    /// Like `submit`, also naming reports that left memory only because the hot
    /// zone is full (#138). The SQLite writer keeps them as cold rows; writers
    /// without a cold zone treat them as removed.
    func submit(_ snapshot: InboxSnapshot, evicting evicted: [Report])
}

extension InboxWriting {
    func submit(_ snapshot: InboxSnapshot, evicting evicted: [Report]) { submit(snapshot) }
}

/// Serial writer owning the store's `InboxPersistence`. Staged generations are
/// drained by the next commit (coalescing window, quit, sleep, or synchronous
/// persist mode), so a burst collapses into one commit and a crash loses at most
/// the last uncommitted coalescing window.
final class BackgroundInboxWriter: InboxWriting, @unchecked Sendable {
    /// `.utility` suits the background window commits; waiting callers boost the
    /// block they wait on (see `commitNow`).
    private let queue = DispatchQueue(label: "sonori.inbox-writer", qos: .utility)
    private let persistence: InboxPersistence
    private let lock = NSLock()
    private var staged: InboxSnapshot?
    private var lastCommitOnMain = false
    /// Diagnostic for tests: whether the last commit ran on the main thread.
    var lastCommitRanOnMain: Bool { lock.withLock { lastCommitOnMain } }

    init(persistence: InboxPersistence) { self.persistence = persistence }

    func submit(_ snapshot: InboxSnapshot) {
        lock.withLock { staged = snapshot }
    }

    func commitNow() throws {
        // Not queue.sync: GCD documents that sync invokes the block on the current
        // thread when possible, and commits must never run on the MainActor.
        // Not async + a bare semaphore either: a semaphore does not donate the
        // waiter's QoS, so the main thread would wait on a `.utility` queue
        // (priority inversion). Waiting on a DispatchWorkItem propagates the
        // waiter's QoS to that block and overrides the serial queue ahead of it.
        let result = FailureBox()
        let item = DispatchWorkItem { [self] in result.error = drain() }
        queue.async(execute: item)
        item.wait()
        if let failure = result.error { throw failure }
    }

    func commitInBackground(_ completion: @escaping @Sendable (String?) -> Void) {
        queue.async { [self] in completion(drain().map { "\($0)" }) }
    }

    /// Runs on `queue` only. Returns the commit failure, keeping that generation
    /// staged (unless a newer one arrived) so a later commit retries it.
    private func drain() -> Error? {
        guard let snapshot = lock.withLock({ () -> InboxSnapshot? in
            let value = staged; staged = nil; return value
        }) else { return nil }
        do {
            try persistence.save(snapshot)
            lock.withLock { lastCommitOnMain = Thread.isMainThread }
            return nil
        } catch {
            lock.withLock { if staged == nil { staged = snapshot } }
            return error
        }
    }
}

/// Carries one waited commit's result out of the writer block: written on the
/// writer queue, read by the waiting thread after `DispatchWorkItem.wait()`
/// returns. TSan does not see `wait()` as a happens-before edge, so the field
/// is guarded by a lock rather than relying on the wait for ordering.
final class FailureBox: @unchecked Sendable {
    private let lock = NSLock()
    private var stored: Error?
    var error: Error? {
        get { lock.withLock { stored } }
        set { lock.withLock { stored = newValue } }
    }
}
