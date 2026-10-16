import Foundation
import Security
import SonoriAudio
import SonoriCore

/// Only Sonori-created credentials. Never reads environment variables or another app's keychain.
@MainActor final class TextServiceCredentials {
    static let shared = TextServiceCredentials()
    private let inMemory: Bool
    init(inMemory: Bool = ProcessInfo.processInfo.arguments.contains("--ui-smoke-test") || ProcessInfo.processInfo.arguments.contains("--installation-check")) { self.inMemory = inMemory }
    static func query(_ id: UUID) -> [String: Any] {
        [kSecClass as String:kSecClassGenericPassword, kSecAttrService as String:"com.sonori.agentvoice.text-service", kSecAttrAccount as String:id.uuidString]
    }
    private var fixtureKeys: [UUID: String] = [:]
    func read(_ id: UUID) -> String? {
        if inMemory { return fixtureKeys[id] }
        var q = Self.query(id); q[kSecReturnData as String] = true; q[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &result) == errSecSuccess, let data = result as? Data else { return nil }
        return String(data:data, encoding:.utf8)
    }
    func save(_ value: String, id: UUID) throws {
        if inMemory { fixtureKeys[id] = value; return }
        let q = Self.query(id), data = Data(value.utf8)
        let update = SecItemUpdate(q as CFDictionary, [kSecValueData as String:data] as CFDictionary)
        if update == errSecSuccess { return }
        guard update == errSecItemNotFound else { throw TextProcessingFailure.configuration }
        var insert = q; insert[kSecValueData as String] = data
        insert[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        guard SecItemAdd(insert as CFDictionary,nil) == errSecSuccess else { throw TextProcessingFailure.configuration }
    }
    func remove(_ id: UUID) throws {
        if inMemory { fixtureKeys[id] = nil; return }
        let status = SecItemDelete(Self.query(id) as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw TextProcessingFailure.configuration }
    }
    func configure(_ proposed: TextServiceSettings, key: String, reading: ReadingSettings, store: InboxStore, fallbackKey: String? = nil) throws {
        _ = try proposed.validatedURL()
        let old = store.snapshot.textService
        var settings = proposed
        // Keep one credential identity through edits; never orphan a key on a model/URL change.
        settings.id = old?.id ?? proposed.id
        let previousKey = read(settings.id)
        let changedProvider = old != nil && old?.provider != settings.provider
        guard !key.isEmpty || (!changedProvider && previousKey != nil) else { throw TextProcessingFailure.missingKey }
        let oldFallback = fallbackKey == nil ? nil : read(SummaryRouting.geminiCredentialID)
        if !key.isEmpty { try save(key, id: settings.id) }
        do {
            if let fallbackKey { try save(fallbackKey, id: SummaryRouting.geminiCredentialID) }
            try store.update { state in
                state.textService = settings; state.milestoneReading = reading
                if changedProvider {
                    for i in state.queue.indices { state.queue[i].textService = nil }
                }
            }
        } catch {
            if fallbackKey != nil {
                if let oldFallback { try save(oldFallback, id: SummaryRouting.geminiCredentialID) }
                else { try remove(SummaryRouting.geminiCredentialID) }
            }
            if let previousKey { try save(previousKey, id: settings.id) }
            else { try remove(settings.id) }
            throw error
        }
    }
    func disable(store: InboxStore) throws {
        // Delete first: a failed inbox write leaves a retryable configuration without a usable key.
        let ids = Set(([store.snapshot.textService] + store.snapshot.queue.map(\.textService)).compactMap { $0?.id })
        for id in ids { try remove(id) }
        try remove(SummaryRouting.geminiCredentialID)
        ReportTextService.pool.invalidateAll()  // #142: no warm connection outlives a deleted key.
        try store.update { state in
            state.textService = nil
            for i in state.queue.indices { state.queue[i].textService = nil }
        }
    }
}
