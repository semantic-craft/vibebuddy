import Foundation
import SonoriAudio

/// Every store instance participates: a read may finish after another instance
/// has saved or deleted the same provider. Only this process's writes are ordered.
final class VoiceCredentialMutations: @unchecked Sendable {
    static let shared = VoiceCredentialMutations()
    private let lock = NSLock()
    private var revisions: [VoiceProvider: UInt64] = [:]

    func revision(_ provider: VoiceProvider) -> UInt64 {
        lock.withLock { revisions[provider, default: 0] }
    }
    func invalidate(_ provider: VoiceProvider) {
        lock.withLock { revisions[provider, default: 0] &+= 1 }
    }
    func write(_ provider: VoiceProvider, operation: @escaping @Sendable () throws -> Void) async throws {
        invalidate(provider)
        try await keychainMutation {
            self.invalidate(provider)
            defer { self.invalidate(provider) }
            try operation()
        }
    }
    func repair(_ provider: VoiceProvider, revision: UInt64, deadline: TimeInterval,
                operation: @escaping @Sendable () throws -> Void) async throws {
        let ticket = CredentialRepairTicket()
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
                ticket.register(continuation)
                keychainWorkQueue.async {
                    guard self.revision(provider) == revision else { ticket.skip(); return }
                    guard ticket.begin(before: deadline) else { return }
                    self.invalidate(provider)
                    defer { self.invalidate(provider) }
                    do { try operation(); ticket.finish(.success(())) }
                    catch { ticket.finish(.failure(error)) }
                }
                DispatchQueue.global().asyncAfter(deadline: .now() + max(0, deadline - ProcessInfo.processInfo.systemUptime)) {
                    ticket.expire(SpeechSynthesisFailure.keychainTimedOut)
                }
            }
        } onCancel: {
            ticket.expire(CancellationError())
        }
    }
}

/// Timeout/cancellation may withdraw a queued repair, never an already-started
/// SecItem mutation. After begin, the caller awaits its real result, like save.
private final class CredentialRepairTicket: @unchecked Sendable {
    private enum Phase { case pending, started, finished }
    private let lock = NSLock()
    private var phase = Phase.pending
    private var continuation: CheckedContinuation<Void, Error>?
    private var result: Result<Void, Error>?

    func register(_ continuation: CheckedContinuation<Void, Error>) {
        let result = lock.withLock { () -> Result<Void, Error>? in
            if let result { return result }
            self.continuation = continuation
            return nil as Result<Void, Error>?
        }
        if let result { continuation.resume(with: result) }
    }
    func begin(before deadline: TimeInterval) -> Bool {
        var expired = false
        let started = lock.withLock {
            guard phase == .pending else { return false }
            if ProcessInfo.processInfo.systemUptime >= deadline { expired = true; return false }
            phase = .started
            return true
        }
        if expired { expire(SpeechSynthesisFailure.keychainTimedOut) }
        return started
    }
    func skip() { expire(CredentialMutationFailure.superseded) }
    func expire(_ error: Error) { resolve(.failure(error), if: .pending) }
    func finish(_ result: Result<Void, Error>) { resolve(result, if: .started) }
    private func resolve(_ result: Result<Void, Error>, if expected: Phase) {
        let continuation = lock.withLock {
            guard phase == expected else { return nil as CheckedContinuation<Void, Error>? }
            phase = .finished
            self.result = result
            let continuation = self.continuation
            self.continuation = nil
            return continuation
        }
        continuation?.resume(with: result)
    }
}
