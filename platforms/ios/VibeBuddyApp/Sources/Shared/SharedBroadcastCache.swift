import Foundation

public struct CachedBroadcastEntry: Equatable, Sendable {
    public let envelope: V2BroadcastEnvelope
    public let audioFileURL: URL?

    public init(envelope: V2BroadcastEnvelope, audioFileURL: URL?) {
        self.envelope = envelope
        self.audioFileURL = audioFileURL
    }
}

public final class SharedBroadcastCache: @unchecked Sendable {
    private let baseDirectory: URL
    private let fileQueue = DispatchQueue(label: "com.vibebuddy.app.shared-broadcast-cache")

    public static let shared = SharedBroadcastCache(baseDirectory: SharedBroadcastCache.defaultDirectory())

    public init(baseDirectory: URL) {
        self.baseDirectory = baseDirectory
    }

    public static func defaultDirectory() -> URL {
        if let groupURL = FileManager.default.containerURL(
            forSecurityApplicationGroupIdentifier: BroadcastWireConstants.appGroupIdentifier
        ) {
            return groupURL.appendingPathComponent("BroadcastCache", isDirectory: true)
        }
        let fallback = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        return fallback.appendingPathComponent("VibeBuddyBroadcastCache", isDirectory: true)
    }

    public func save(envelope: V2BroadcastEnvelope, audioData: Data?) throws -> URL? {
        let validated = try envelope.validated()
        if let audioData, audioData.count > BroadcastWireConstants.maxAudioBytes {
            throw BroadcastContractError.audioTooLarge(
                actual: audioData.count,
                limit: BroadcastWireConstants.maxAudioBytes
            )
        }

        return try fileQueue.sync {
            try ensureDirectory()
            let safeID = sanitizedFileStem(validated.id)
            let jsonURL = baseDirectory.appendingPathComponent("\(safeID).json")
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.sortedKeys]
            let jsonData = try encoder.encode(validated)
            try jsonData.write(to: jsonURL, options: .atomic)

            var writtenAudioURL: URL?
            if let audioData, !audioData.isEmpty {
                let m4aURL = baseDirectory.appendingPathComponent("\(safeID).m4a")
                try audioData.write(to: m4aURL, options: .atomic)
                writtenAudioURL = m4aURL
            }

            pruneLocked(limit: BroadcastWireConstants.maxRetainedItems)
            return writtenAudioURL
        }
    }

    public func loadAll() -> [CachedBroadcastEntry] {
        fileQueue.sync {
            guard let files = try? FileManager.default.contentsOfDirectory(
                at: baseDirectory,
                includingPropertiesForKeys: nil,
                options: [.skipsHiddenFiles]
            ) else {
                return []
            }

            var entries: [CachedBroadcastEntry] = []
            for file in files where file.pathExtension == "json" {
                guard let data = try? Data(contentsOf: file),
                      let envelope = try? V2BroadcastEnvelope.decodeJSON(data) else {
                    continue
                }
                let audioURL = file.deletingPathExtension().appendingPathExtension("m4a")
                let existingAudio = FileManager.default.fileExists(atPath: audioURL.path) ? audioURL : nil
                entries.append(CachedBroadcastEntry(envelope: envelope, audioFileURL: existingAudio))
            }

            return entries.sorted { lhs, rhs in
                if lhs.envelope.createdAtSecs != rhs.envelope.createdAtSecs {
                    return lhs.envelope.createdAtSecs > rhs.envelope.createdAtSecs
                }
                return lhs.envelope.id > rhs.envelope.id
            }
        }
    }

    public func audioURL(for broadcastID: String) -> URL? {
        fileQueue.sync {
            let safeID = sanitizedFileStem(broadcastID)
            let url = baseDirectory.appendingPathComponent("\(safeID).m4a")
            return FileManager.default.fileExists(atPath: url.path) ? url : nil
        }
    }

    public func removeAll() {
        fileQueue.sync {
            try? FileManager.default.removeItem(at: baseDirectory)
        }
    }

    private func ensureDirectory() throws {
        try FileManager.default.createDirectory(
            at: baseDirectory,
            withIntermediateDirectories: true,
            attributes: nil
        )
    }

    private func pruneLocked(limit: Int) {
        guard limit > 0,
              let files = try? FileManager.default.contentsOfDirectory(
                  at: baseDirectory,
                  includingPropertiesForKeys: nil,
                  options: [.skipsHiddenFiles]
              ) else {
            return
        }

        let jsonFiles = files.filter { $0.pathExtension == "json" }
        guard jsonFiles.count > limit else { return }

        let ranked: [(URL, Int64)] = jsonFiles.map { url in
            let timestamp: Int64
            if let data = try? Data(contentsOf: url),
               let env = try? V2BroadcastEnvelope.decodeJSON(data) {
                timestamp = env.createdAtSecs
            } else {
                timestamp = 0
            }
            return (url, timestamp)
        }.sorted { $0.1 > $1.1 }

        for (staleURL, _) in ranked.dropFirst(limit) {
            try? FileManager.default.removeItem(at: staleURL)
            let audioURL = staleURL.deletingPathExtension().appendingPathExtension("m4a")
            try? FileManager.default.removeItem(at: audioURL)
        }
    }

    private func sanitizedFileStem(_ raw: String) -> String {
        let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-_"))
        let cleaned = raw.unicodeScalars.map { allowed.contains($0) ? Character($0) : "_" }
        let stem = String(cleaned)
        return stem.isEmpty ? "item" : stem
    }
}
