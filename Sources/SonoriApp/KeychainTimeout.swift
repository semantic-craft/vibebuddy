import Foundation

/// Hands the continuation to whichever finishes first: the worker or the timeout.
final class TimeoutGate: @unchecked Sendable {
    private let lock = NSLock()
    private var fired = false
    func once(_ body: () -> Void) {
        lock.lock(); defer { lock.unlock() }
        guard !fired else { return }
        fired = true
        body()
    }
}

/// Runs `operation` on a worker queue and races it against the timeout, resuming
/// with `timeoutFailure` when the budget lapses first. The continuation resumes
/// exactly once; a timed-out SecItem call keeps its worker thread until Security
/// resolves it, but the caller is free immediately. Shared by every keychain
/// store so a never-shown SecurityAgent dialog (#156) suspends callers instead of
/// blocking the main thread.
nonisolated func withTimeout<T: Sendable, Failure: Error & Sendable>(
    _ seconds: TimeInterval, timingOutWith timeoutFailure: Failure,
    _ operation: @escaping @Sendable () throws -> T) async throws -> T {
    try await withCheckedThrowingContinuation { continuation in
        let gate = TimeoutGate()
        DispatchQueue.global(qos: .userInitiated).async {
            do { let value = try operation(); gate.once { continuation.resume(returning: value) } }
            catch { gate.once { continuation.resume(throwing: error) } }
        }
        DispatchQueue.global().asyncAfter(deadline: .now() + seconds) {
            gate.once { continuation.resume(throwing: timeoutFailure) }
        }
    }
}
