import Foundation

/// Serial writer owning the store's `InboxPersistence` (#136). `submit` stages the latest
/// snapshot; the next commit (coalescing window, quit, sleep, or synchronous persist mode)
/// drains it, so a burst collapses into one write and a crash loses at most the last window.
final class BackgroundInboxWriter: @unchecked Sendable {
    /// `.utility` suits the background window commits; waiting callers boost the
    /// block they wait on (see `commitNow`).
    private let queue = DispatchQueue(label: "sonori.inbox-writer", qos: .utility)
    private let persistence: InboxPersistence
    private let lock = NSLock()
    private var staged: InboxSnapshot?

    init(persistence: InboxPersistence) { self.persistence = persistence }

    func submit(_ snapshot: InboxSnapshot) {
        lock.withLock { staged = snapshot }
    }

    /// Drains the staged generation on the writer and waits for it. Throws when the commit
    /// failed; disk keeps the previous generation.
    func commitNow() throws {
        // Not queue.sync: GCD documents that sync invokes the block on the current
        // thread when possible, and commits must never run on the MainActor.
        // Waiting on a DispatchWorkItem propagates the waiter's QoS to that block.
        let result = FailureBox()
        let item = DispatchWorkItem { [self] in result.error = drain() }
        queue.async(execute: item)
        item.wait()
        if let failure = result.error { throw failure }
    }

    /// Drains without blocking the caller; `completion` runs on the writer with the failure
    /// description, or nil on success. A failed generation stays staged for the next commit.
    func commitInBackground(_ completion: @escaping @Sendable (String?) -> Void) {
        queue.async { [self] in completion(drain().map { "\($0)" }) }
    }

    private func drain() -> Error? {
        guard let snapshot = lock.withLock({ () -> InboxSnapshot? in
            let value = staged; staged = nil; return value
        }) else { return nil }
        do {
            try persistence.save(snapshot)
            return nil
        } catch {
            lock.withLock { if staged == nil { staged = snapshot } }
            return error
        }
    }
}

/// Carries one waited commit's result out of the writer block; guarded by a lock because
/// TSan does not see `DispatchWorkItem.wait()` as a happens-before edge.
final class FailureBox: @unchecked Sendable {
    private let lock = NSLock()
    private var stored: Error?
    var error: Error? {
        get { lock.withLock { stored } }
        set { lock.withLock { stored = newValue } }
    }
}
