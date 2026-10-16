import Foundation
import CryptoKit

/// The manifest is the only commit point. Immutable bodies are published first;
/// a failed manifest write leaves the previous generation fully readable.
/// Confined to the owning writer's serial queue (#136), except the write
/// counters: the writer updates them while the main thread reads them through
/// `InboxStore.commitCount` / `writtenBytes`, so they sit behind `countersLock`.
final class InboxPersistence: @unchecked Sendable {
    struct Body: Codable, Equatable {
        var id: String
        var text: String
        var requirementContext: String?
    }
    struct Manifest: Codable {
        var version = 4
        var bodies: String
        var snapshot: InboxSnapshot
    }
    let url: URL
    private var lastBodies: [Body]?
    private var bodyFile: String?
    private var lastManifest: SHA256.Digest?
    private struct Counters { var manifestWrites = 0, bodyWrites = 0, bytesWritten = 0 }
    private let countersLock = NSLock()
    private var counters = Counters()
    var manifestWrites: Int { countersLock.withLock { counters.manifestWrites } }
    var bodyWrites: Int { countersLock.withLock { counters.bodyWrites } }
    var bytesWritten: Int { countersLock.withLock { counters.bytesWritten } }
    init(url: URL) { self.url = url }

    func load() throws -> (InboxSnapshot, Bool) {
        let data = try Data(contentsOf: url)
        let decoder = JSONDecoder()
        struct Header: Decodable { var version: Int }
        let version = try decoder.decode(Header.self, from: data).version
        if version != 4 {
            guard [1, 2, 3].contains(version) else { throw InboxFailure.unsupportedVersion }
            return (try decoder.decode(InboxSnapshot.self, from: data), true)
        }
        let manifest = try decoder.decode(Manifest.self, from: data)
        // Only our own content-addressed sibling, never a path from imported JSON.
        let prefix = url.lastPathComponent + ".bodies-"
        guard manifest.bodies.hasPrefix(prefix), manifest.bodies.hasSuffix(".json"),
              manifest.bodies == URL(fileURLWithPath: manifest.bodies).lastPathComponent else { throw InboxFailure.unsupportedVersion }
        let bodyData = try Data(contentsOf: url.deletingLastPathComponent().appendingPathComponent(manifest.bodies))
        let expected = prefix + SHA256.hash(data: bodyData).map { String(format: "%02x", $0) }.joined() + ".json"
        guard manifest.bodies == expected else { throw CocoaError(.fileReadCorruptFile) }
        let bodies = try decoder.decode([Body].self, from: bodyData)
        var snapshot = manifest.snapshot
        guard bodies.count == snapshot.reports.count else { throw CocoaError(.fileReadCorruptFile) }
        for i in snapshot.reports.indices {
            guard snapshot.reports[i].id == bodies[i].id else { throw CocoaError(.fileReadCorruptFile) }
            snapshot.reports[i].text = bodies[i].text
            snapshot.reports[i].requirementContext = bodies[i].requirementContext
        }
        lastBodies = bodies; bodyFile = manifest.bodies; lastManifest = SHA256.hash(data: data)
        return (snapshot, false)
    }

    @discardableResult func save(_ snapshot: InboxSnapshot) throws -> Bool {
        let encoder = JSONEncoder(); encoder.outputFormatting = [.sortedKeys]
        let bodies = snapshot.reports.map { Body(id: $0.id, text: $0.text, requirementContext: $0.requirementContext) }
        var nextBodyFile = bodyFile
        var bodyData: Data?
        if bodies != lastBodies {
            let data = try encoder.encode(bodies)
            nextBodyFile = url.lastPathComponent + ".bodies-" + SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined() + ".json"
            bodyData = data
        }
        guard let nextBodyFile else { throw CocoaError(.fileWriteUnknown) }
        var metadata = snapshot
        for i in metadata.reports.indices { metadata.reports[i].text = ""; metadata.reports[i].requirementContext = nil }
        let data = try encoder.encode(Manifest(bodies: nextBodyFile, snapshot: metadata))
        let digest = SHA256.hash(data: data)
        guard digest != lastManifest else { return false }
        let directory = url.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        if let bodyData {
            try write(bodyData, to: directory.appendingPathComponent(nextBodyFile))
            countersLock.withLock { counters.bodyWrites += 1 }
        }
        try write(data, to: url)
        countersLock.withLock { counters.manifestWrites += 1 }
        lastBodies = bodies; bodyFile = nextBodyFile; lastManifest = digest
        // Only remove generations belonging to this inbox, after the commit point.
        for file in (try? FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil)) ?? []
        where file.lastPathComponent.hasPrefix(url.lastPathComponent + ".bodies-") && file.pathExtension == "json" && file.lastPathComponent != nextBodyFile {
            try? FileManager.default.removeItem(at: file)
        }
        return true
    }
    private func write(_ data: Data, to target: URL) throws {
        try data.write(to: target, options: [.atomic, .completeFileProtectionUnlessOpen])
        countersLock.withLock { counters.bytesWritten += data.count }
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: target.path)
    }
}
