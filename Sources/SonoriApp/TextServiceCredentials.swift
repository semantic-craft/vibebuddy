import Foundation
import Security
import Combine
import SonoriAudio
import SonoriCore

/// Only Sonori-created credentials. Never reads environment variables or another app's keychain.
@MainActor final class TextServiceCredentials: ObservableObject {
    @Published private(set) var writing = false
    @Published private(set) var waitingForSystem = false
    private var configuring = false
    private let configurationWaiters = IdleWaiters<Int>()
    private(set) var configurationRevision = 0
    static let shared = TextServiceCredentials.live()
    /// Isolated verification runs keep keys in memory, decided by the same rule as voice
    /// credentials (`VerificationRuntime.isIsolated`), so no isolated run reads the real keychain.
    static func live(arguments: [String] = ProcessInfo.processInfo.arguments) -> TextServiceCredentials {
        TextServiceCredentials(inMemory: VerificationRuntime.isIsolated(arguments))
    }
    /// Same budget as `KeychainVoiceCredentials`: a read may wait on a SecurityAgent
    /// dialog that never comes on screen (#156), so reads run on a worker queue via
    /// the shared `withTimeout` and give up with `keychainTimedOut` instead.
    static let readTimeout: TimeInterval = 5
    private let inMemory: Bool
    private let timeout: TimeInterval
    /// `rawRead` is the blocking SecItem path; tests substitute a stub. It always
    /// runs on `withTimeout`'s worker queue, never on the caller's thread.
    private let rawRead: @Sendable (UUID) -> String?
    private let rawSave: @Sendable (String, UUID) throws -> Void
    private let rawRemove: @Sendable (UUID) throws -> Void
    init(inMemory: Bool = false,
         rawRead: @escaping @Sendable (UUID) -> String? = { TextServiceCredentials.readItem($0) },
         rawSave: @escaping @Sendable (String, UUID) throws -> Void = { try TextServiceCredentials.saveItem($0, id: $1) },
         rawRemove: @escaping @Sendable (UUID) throws -> Void = { try TextServiceCredentials.removeItem($0) },
         readTimeout: TimeInterval = TextServiceCredentials.readTimeout) {
        self.inMemory = inMemory
        self.rawRead = rawRead
        self.rawSave = rawSave; self.rawRemove = rawRemove
        self.timeout = readTimeout
    }
    nonisolated static func query(_ id: UUID) -> [String: Any] {
        [kSecClass as String:kSecClassGenericPassword, kSecAttrService as String:"com.sonori.agentvoice.text-service", kSecAttrAccount as String:id.uuidString]
    }
    private var fixtureKeys: [UUID: String] = [:]
    var isInMemory: Bool { inMemory }
    func read(_ id: UUID) async throws -> String? {
        try await configurationWaiters.wait(for: 0) { configuring }
        return try await readUnblocked(id)
    }
    /// A queued summary may already hold the old destination. If configuration
    /// changes while it waits for the key, do not pair that destination with a
    /// newly saved credential.
    func read(_ id: UUID, ifUnchangedSince revision: Int) async throws -> String? {
        let key = try await read(id)
        guard revision == configurationRevision else { throw TextProcessingFailure.configuration }
        return key
    }
    /// The key for one summary attempt with `service`. A configuration change during the
    /// read fails the attempt rather than pairing an old destination with a new key; the
    /// Gemini backup falls back to the Gemini voice key.
    func summaryKey(for service: TextServiceSettings, voiceGeminiKey: () async -> String?) async throws -> String {
        let revision = configurationRevision
        var key = try await read(service.id, ifUnchangedSince: revision)
        if key == nil, service.id == SummaryRouting.geminiCredentialID { key = await voiceGeminiKey() }
        guard revision == configurationRevision else { throw TextProcessingFailure.configuration }
        guard let key else { throw TextProcessingFailure.missingKey }
        return key
    }
    private func readUnblocked(_ id: UUID) async throws -> String? {
        if inMemory { return fixtureKeys[id] }
        let raw = rawRead
        return try await withTimeout(timeout, timingOutWith: TextProcessingFailure.keychainTimedOut) { raw(id) }
    }
    /// Reads the item with blocking SecItem calls; entry format unchanged.
    nonisolated private static func readItem(_ id: UUID) -> String? {
        var q = query(id); q[kSecReturnData as String] = true; q[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &result) == errSecSuccess, let data = result as? Data else { return nil }
        return String(data:data, encoding:.utf8)
    }
    private func mutate(_ body: @escaping @Sendable () throws -> Void) async throws {
        guard !writing else { throw CredentialMutationFailure.inProgress }
        writing = true; waitingForSystem = false
        let warning = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(5)) } catch { return }
            self?.waitingForSystem = true
        }
        defer { warning.cancel(); writing = false; waitingForSystem = false }
        try await keychainMutation(body)
    }
    func save(_ value: String, id: UUID) async throws {
        if inMemory { fixtureKeys[id] = value; return }
        let raw = rawSave
        try await mutate { try raw(value, id) }
    }
    func remove(_ id: UUID) async throws {
        if inMemory { fixtureKeys[id] = nil; return }
        let raw = rawRemove
        try await mutate { try raw(id) }
    }
    nonisolated private static func saveItem(_ value: String, id: UUID) throws {
        let q = Self.query(id), data = Data(value.utf8)
        let update = SecItemUpdate(q as CFDictionary, [kSecValueData as String:data] as CFDictionary)
        if update == errSecSuccess { return }
        guard update == errSecItemNotFound else { throw TextProcessingFailure.configuration }
        var insert = q; insert[kSecValueData as String] = data
        insert[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        guard SecItemAdd(insert as CFDictionary,nil) == errSecSuccess else { throw TextProcessingFailure.configuration }
    }
    nonisolated private static func removeItem(_ id: UUID) throws {
        let status = SecItemDelete(Self.query(id) as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw TextProcessingFailure.configuration }
    }
    func configure(_ proposed: TextServiceSettings, key: String, reading: ReadingSettings, store: InboxStore, fallbackKey: String? = nil) async throws {
        guard !configuring else { throw CredentialMutationFailure.inProgress }
        configuring = true
        configurationRevision &+= 1
        defer { configuring = false; configurationRevision &+= 1; configurationWaiters.resumeAll(0) }
        _ = try proposed.validatedURL()
        let old = store.snapshot.textService
        var settings = proposed
        // Keep one credential identity through edits; never orphan a key on a model/URL change.
        settings.id = old?.id ?? proposed.id
        let previousKey = try await readUnblocked(settings.id)
        let changedProvider = old != nil && old?.provider != settings.provider
        guard !key.isEmpty || (!changedProvider && previousKey != nil) else { throw TextProcessingFailure.missingKey }
        let oldFallback = fallbackKey == nil ? nil : try await readUnblocked(SummaryRouting.geminiCredentialID)
        if !key.isEmpty { try await save(key, id: settings.id) }
        do {
            if let fallbackKey { try await save(fallbackKey, id: SummaryRouting.geminiCredentialID) }
            try store.update { state in
                state.textService = settings; state.milestoneReading = reading
                if changedProvider {
                    for i in state.queue.indices { state.queue[i].textService = nil }
                }
            }
        } catch {
            if fallbackKey != nil {
                if let oldFallback { try await save(oldFallback, id: SummaryRouting.geminiCredentialID) }
                else { try await remove(SummaryRouting.geminiCredentialID) }
            }
            if let previousKey { try await save(previousKey, id: settings.id) }
            else { try await remove(settings.id) }
            throw error
        }
    }
    func disable(store: InboxStore) async throws {
        guard !configuring else { throw CredentialMutationFailure.inProgress }
        configuring = true
        configurationRevision &+= 1
        defer { configuring = false; configurationRevision &+= 1; configurationWaiters.resumeAll(0) }
        // Delete first: a failed inbox write leaves a retryable configuration without a usable key.
        let ids = Set(([store.snapshot.textService] + store.snapshot.queue.map(\.textService)).compactMap { $0?.id })
        for id in ids { try await remove(id) }
        try await remove(SummaryRouting.geminiCredentialID)
        ReportTextService.pool.invalidateAll()  // #142: no warm connection outlives a deleted key.
        try store.update { state in
            state.textService = nil
            for i in state.queue.indices { state.queue[i].textService = nil }
        }
    }
}
