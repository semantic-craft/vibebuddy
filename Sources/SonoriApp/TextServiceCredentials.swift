import Foundation
import Security
import SonoriCore

/// Only Sonori-created credentials. Never reads environment variables or another app's keychain.
enum TextServiceCredentials {
    static func query(_ id: UUID) -> [String: Any] {
        [kSecClass as String:kSecClassGenericPassword, kSecAttrService as String:"com.sonori.agentvoice.text-service", kSecAttrAccount as String:id.uuidString]
    }
    @MainActor private static var fixtureKeys: [UUID: String] = [:]
    @MainActor static func read(_ id: UUID) -> String? {
        if ProcessInfo.processInfo.arguments.contains("--ui-smoke-test") || ProcessInfo.processInfo.arguments.contains("--installation-check") { return fixtureKeys[id] }
        var q = query(id); q[kSecReturnData as String] = true; q[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &result) == errSecSuccess, let data = result as? Data else { return nil }
        return String(data:data, encoding:.utf8)
    }
    @MainActor static func save(_ value: String, id: UUID) throws {
        if ProcessInfo.processInfo.arguments.contains("--ui-smoke-test") || ProcessInfo.processInfo.arguments.contains("--installation-check") { fixtureKeys[id] = value; return }
        let q = query(id), data = Data(value.utf8)
        let update = SecItemUpdate(q as CFDictionary, [kSecValueData as String:data] as CFDictionary)
        if update == errSecSuccess { return }
        guard update == errSecItemNotFound else { throw TextProcessingFailure.configuration }
        var insert = q; insert[kSecValueData as String] = data
        insert[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        guard SecItemAdd(insert as CFDictionary,nil) == errSecSuccess else { throw TextProcessingFailure.configuration }
    }
}
