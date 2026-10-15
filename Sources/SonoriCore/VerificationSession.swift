import Foundation
import Darwin

/// Owns only a marked, locked verification directory and its unique preference domain.
@MainActor public final class VerificationSession {
    public static let prefix = "SonoriUISmoke-"
    public let directory: URL
    public let domain: String
    public let defaults: UserDefaults
    public let storeLease: StoreLease
    private var cleaned = false
    private static let marker = "verification-session.json"
    public enum Failure: Error { case ownershipChanged }

    public init(temporaryRoot: URL = FileManager.default.temporaryDirectory) throws {
        let root = temporaryRoot.resolvingSymlinksInPath()
        try Self.recover(in: root)
        domain = Self.prefix + UUID().uuidString
        directory = root.appendingPathComponent(domain, isDirectory: true)
        defaults = VerificationDefaults(suiteName: domain)!
        storeLease = try StoreLease(directory: directory)
        do {
            let record = try JSONEncoder().encode(["domain": domain, "pid": String(ProcessInfo.processInfo.processIdentifier)])
            try record.write(to: directory.appendingPathComponent(Self.marker), options: .atomic)
        } catch {
            try? FileManager.default.removeItem(at: directory)
            throw error
        }
    }

    private static func owned(_ directory: URL) -> Bool {
        let name = directory.lastPathComponent
        guard name.hasPrefix(prefix), UUID(uuidString: String(name.dropFirst(prefix.count))) != nil,
              let attributes = try? FileManager.default.attributesOfItem(atPath: directory.path),
              attributes[.ownerAccountID] as? UInt32 == getuid(),
              attributes[.type] as? FileAttributeType == .typeDirectory else { return false }
        let markerURL = directory.appendingPathComponent(marker)
        let lockURL = directory.appendingPathComponent("writer.lock")
        guard let markerAttributes = try? FileManager.default.attributesOfItem(atPath: markerURL.path),
              markerAttributes[.type] as? FileAttributeType == .typeRegular,
              let lockAttributes = try? FileManager.default.attributesOfItem(atPath: lockURL.path),
              lockAttributes[.type] as? FileAttributeType == .typeRegular,
              let data = try? Data(contentsOf: markerURL),
              let record = try? JSONDecoder().decode([String: String].self, from: data) else { return false }
        return record["domain"] == name
    }

    public static func recover(in root: URL) throws {
        var failure: Error?
        for directory in try FileManager.default.contentsOfDirectory(at: root.resolvingSymlinksInPath(), includingPropertiesForKeys: nil) {
            guard owned(directory) else { continue }
            do {
                let lock: StoreLease
                do { lock = try StoreLease(directory: directory) }
                catch StoreLease.Failure.alreadyOpen { continue }
                try withExtendedLifetime(lock) {
                    guard owned(directory) else { throw Failure.ownershipChanged }
                    let domain = directory.lastPathComponent
                    try clearPreferences(domain)
                    try FileManager.default.removeItem(at: directory)
                }
            } catch { if failure == nil { failure = error } }
        }
        if let failure { throw failure }
    }

    private static func clearPreferences(_ domain: String) throws {
        // Current sessions never persist preferences. Handle only earlier marked sessions
        // that actually left a file; creating a defaults client here can itself leave one.
        let file = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Preferences").appendingPathComponent(domain + ".plist")
        guard FileManager.default.fileExists(atPath: file.path) else { return }
        let attributes = try FileManager.default.attributesOfItem(atPath: file.path)
        guard attributes[.type] as? FileAttributeType == .typeRegular,
              attributes[.ownerAccountID] as? UInt32 == getuid() else { throw Failure.ownershipChanged }
        let defaults = UserDefaults(suiteName: domain)!
        defaults.removePersistentDomain(forName: domain)
        defaults.synchronize()
        try FileManager.default.removeItem(at: file)
    }

    public func cleanup() throws {
        guard !cleaned else { return }
        guard Self.owned(directory) else { throw Failure.ownershipChanged }
        defaults.removePersistentDomain(forName: domain)
        try Self.clearPreferences(domain)
        try FileManager.default.removeItem(at: directory)
        cleaned = true
    }
}
