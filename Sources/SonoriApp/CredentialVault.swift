import Foundation
import Security
import SonoriAudio

/// One keychain item Sonori owns. Service and account names are the ones every earlier
/// release wrote, so existing keys keep working without migration.
struct CredentialItem: Hashable, Sendable {
    let service: String
    let account: String
    static func voice(_ provider: VoiceProvider) -> Self {
        Self(service: "com.sonori.agentvoice.voice.\(provider.rawValue)", account: "api-key")
    }
    static func textService(_ id: UUID) -> Self {
        Self(service: "com.sonori.agentvoice.text-service", account: id.uuidString)
    }
    var query: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service, kSecAttrAccount as String: account]
    }
}

/// The keychain layer shared by voice and summary credentials: blocking SecItem calls
/// (callers run them off the main thread, see `KeychainTimeout.swift`) and one write
/// order for every item. Caches, consent and configuration rollback stay with the owners.
enum CredentialVault {
    /// Why a SecItem call failed; owners translate it into their own failure type.
    enum Failure: Error, Equatable { case denied, other }
    struct Read: Sendable {
        let key: String?
        /// Items written before Sonori labelled its own entries need ACL repair (#156).
        let label: String?
    }
    /// Labels items Sonori created; voice reads repair items without it.
    nonisolated static let ownerLabel = "Sonori"
    /// Denial-family statuses mean "authorization needed"; everything else is generic.
    nonisolated static func failure(for status: OSStatus) -> Failure {
        switch status {
        case errSecAuthFailed, errSecUserCanceled, errSecInteractionNotAllowed: .denied
        default: .other
        }
    }
    nonisolated static func copy(_ item: CredentialItem) throws -> Read {
        var query = item.query
        query[kSecReturnData as String] = true; query[kSecReturnAttributes as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound { return Read(key: nil, label: nil) }
        guard status == errSecSuccess, let found = result as? [String: Any], let data = found[kSecValueData as String] as? Data,
              let key = String(data: data, encoding: .utf8) else { throw failure(for: status) }
        return Read(key: key, label: found[kSecAttrLabel as String] as? String)
    }
    /// Updates the value in place, or adds the item when absent. `label` applies to new items only.
    nonisolated static func upsert(_ value: String, _ item: CredentialItem, label: String?) throws {
        let data = Data(value.utf8)
        let status = SecItemUpdate(item.query as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if status == errSecSuccess { return }
        guard status == errSecItemNotFound else { throw failure(for: status) }
        try add(data, item, label: label)
    }
    /// Deletes and re-adds the item so its ACL belongs to this build (#156).
    nonisolated static func recreate(_ value: String, _ item: CredentialItem, label: String?) throws {
        let status = SecItemDelete(item.query as CFDictionary)
        guard status == errSecSuccess else { throw failure(for: status) }
        try add(Data(value.utf8), item, label: label)
    }
    nonisolated static func delete(_ item: CredentialItem) throws {
        let status = SecItemDelete(item.query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw failure(for: status) }
    }
    nonisolated private static func add(_ data: Data, _ item: CredentialItem, label: String?) throws {
        var insert = item.query; insert[kSecValueData as String] = data
        if let label { insert[kSecAttrLabel as String] = label }
        insert[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        let status = SecItemAdd(insert as CFDictionary, nil)
        guard status == errSecSuccess else { throw failure(for: status) }
    }
    static let mutations = CredentialMutations()
}

/// Every credential write in this process, voice or summary, runs here in order. A read
/// may finish after another store instance saved or deleted the same item; the revision
/// tells it so.
final class CredentialMutations: @unchecked Sendable {
    private let lock = NSLock()
    private var revisions: [CredentialItem: UInt64] = [:]

    func revision(_ item: CredentialItem) -> UInt64 {
        lock.withLock { revisions[item, default: 0] }
    }
    func invalidate(_ item: CredentialItem) {
        lock.withLock { revisions[item, default: 0] &+= 1 }
    }
    func write(_ item: CredentialItem, operation: @escaping @Sendable () throws -> Void) async throws {
        invalidate(item)
        try await keychainMutation {
            self.invalidate(item)
            defer { self.invalidate(item) }
            try operation()
        }
    }
    func repair(_ item: CredentialItem, revision: UInt64, deadline: TimeInterval,
                operation: @escaping @Sendable () throws -> Void) async throws {
        let ticket = CredentialRepairTicket()
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
                ticket.register(continuation)
                keychainWorkQueue.async {
                    guard self.revision(item) == revision else { ticket.skip(); return }
                    guard ticket.begin(before: deadline) else { return }
                    self.invalidate(item)
                    defer { self.invalidate(item) }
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
