import Foundation
import CryptoKit

/// The state file: speakers and settings as one JSON document (version 5).
/// Reports and the playback queue live in memory only; Sonori reads progress live and
/// keeps no history. Confined to the owning writer's serial queue.
final class InboxPersistence: @unchecked Sendable {
    static let version = 5
    let url: URL
    private var lastDigest: SHA256.Digest?
    init(url: URL) { self.url = url }

    /// What the file holds: the snapshot without reports and jobs.
    static func stored(_ snapshot: InboxSnapshot) -> InboxSnapshot {
        var value = snapshot
        value.reports = []; value.queue = []; value.version = version
        return value
    }

    func load() throws -> InboxSnapshot {
        let data = try Data(contentsOf: url)
        struct Header: Decodable { var version: Int }
        guard try JSONDecoder().decode(Header.self, from: data).version == Self.version else { throw InboxFailure.unsupportedVersion }
        var snapshot = try JSONDecoder().decode(InboxSnapshot.self, from: data)
        snapshot.reports = []; snapshot.queue = []
        // A pause left from the previous run would silently hold every new report (#236).
        snapshot.paused = false
        // Before #238 a following profile's reading and rule were ignored; now each field counts, so drop the stale ones.
        for i in snapshot.agents.indices where snapshot.platformVoicesUnified != true && snapshot.agents[i].overridesDefaults == false {
            snapshot.agents[i].reading = nil; snapshot.agents[i].milestoneRule = MilestoneRule()
        }
        lastDigest = SHA256.hash(data: data)
        return snapshot
    }

    /// Writes the stored part of `snapshot` atomically; an unchanged document writes nothing.
    @discardableResult func save(_ snapshot: InboxSnapshot) throws -> Bool {
        let encoder = JSONEncoder(); encoder.outputFormatting = [.sortedKeys]
        let data = try encoder.encode(Self.stored(snapshot))
        let digest = SHA256.hash(data: data)
        guard digest != lastDigest else { return false }
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try data.write(to: url, options: [.atomic, .completeFileProtectionUnlessOpen])
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
        lastDigest = digest
        return true
    }
}
