import CloudKit
import Foundation
import OSLog
import Security

public struct MobileBroadcastEvent: Codable, Equatable, Sendable {
    public let schemaVersion: UInt32
    public let id: String
    public let createdAtSecs: Int64
    public let platform: String
    public let platformName: String
    public let speakerLabel: String
    public let headline: String
    public let lead: String
    public let highlights: [String]
    public let spokenScript: String
    public let styleTitle: String
    public let needsAttention: Bool
    public let audioRawBase64: String?

    public init(
        schemaVersion: UInt32 = 2,
        id: String,
        createdAtSecs: Int64,
        platform: String,
        platformName: String,
        speakerLabel: String,
        headline: String,
        lead: String,
        highlights: [String],
        spokenScript: String,
        styleTitle: String,
        needsAttention: Bool,
        audioRawBase64: String? = nil
    ) {
        self.schemaVersion = schemaVersion
        self.id = id
        self.createdAtSecs = createdAtSecs
        self.platform = platform
        self.platformName = platformName
        self.speakerLabel = speakerLabel
        self.headline = headline
        self.lead = lead
        self.highlights = highlights
        self.spokenScript = spokenScript
        self.styleTitle = styleTitle
        self.needsAttention = needsAttention
        self.audioRawBase64 = audioRawBase64
    }
}

public struct MobileBroadcastWireEnvelope: Codable, Equatable, Sendable {
    public let schemaVersion: UInt32
    public let id: String
    public let createdAtSecs: Int64
    public let platform: String
    public let platformName: String
    public let speakerLabel: String
    public let headline: String
    public let lead: String
    public let highlights: [String]
    public let spokenScript: String
    public let styleTitle: String
    public let needsAttention: Bool
    public let hasAudio: Bool
}

public struct CueRecordFields: Equatable, Sendable {
    public let kind: String
    public let nid: String
    public let sid: String
    public let rid: String
    public let sentAt: Date
    public let encryptedTitle: String
    public let encryptedSubtitle: String
    public let encryptedBody: String
    public let encryptedSound: String
    public let encryptedTs: Bool
    public let encryptedTitleArgs: [String]
}

public struct MobileSyncSurfaceState: Equatable, Sendable {
    public var isEnabled: Bool
    public var isAvailable: Bool
    public var statusText: String

    public init(isEnabled: Bool, isAvailable: Bool, statusText: String) {
        self.isEnabled = isEnabled
        self.isAvailable = isAvailable
        self.statusText = statusText
    }
}

public final class CloudKitBroadcastPublisher: @unchecked Sendable {
    public static let containerIdentifier = "iCloud.com.vibebuddy.app"
    public static let zoneName = "Cues"
    public static let recordType = "Cue"
    public static let maxBodyChars = 240
    public static let maxRetainedRecords = 20
    public static let maxRecordAgeSeconds: TimeInterval = 24 * 60 * 60

    private static let logger = Logger(subsystem: "com.vibebuddy.mac", category: "CloudKitBroadcast")
    private static let timeFormatter: DateFormatter = {
        let fmt = DateFormatter()
        fmt.dateFormat = "HH:mm:ss"
        return fmt
    }()

    private let lock = NSLock()
    private var container: CKContainer?
    private var zonePrepared = false
    private let isEntitled: Bool
    private let isIsolated: Bool
    private let onStatusChange: @Sendable (String) -> Void

    public var isAvailable: Bool {
        isEntitled && !isIsolated
    }

    public init(
        isIsolated: Bool,
        entitlementCheck: () -> Bool = CloudKitBroadcastPublisher.hasRequiredCloudKitEntitlements,
        onStatusChange: @escaping @Sendable (String) -> Void = { _ in }
    ) {
        self.isIsolated = isIsolated
        self.isEntitled = !isIsolated && entitlementCheck()
        self.onStatusChange = onStatusChange
    }

    public var initialStatusText: String {
        if isIsolated {
            return "隔离验收模式已停用 iCloud 同步"
        }
        if !isEntitled {
            return "未检测到 iCloud CloudKit 签名权限（仅签名版可用）"
        }
        return "就绪 · \(Self.containerIdentifier)"
    }

    public static func hasRequiredCloudKitEntitlements() -> Bool {
        guard let task = SecTaskCreateFromSelf(nil) else { return false }

        let containersVal = SecTaskCopyValueForEntitlement(
            task,
            "com.apple.developer.icloud-container-identifiers" as CFString,
            nil
        )
        let hasContainer: Bool
        if let containers = containersVal as? [String] {
            hasContainer = containers.contains(containerIdentifier)
        } else {
            hasContainer = false
        }
        guard hasContainer else { return false }

        let servicesVal = SecTaskCopyValueForEntitlement(
            task,
            "com.apple.developer.icloud-services" as CFString,
            nil
        )
        if let services = servicesVal as? [String] {
            return services.contains("CloudKit") || services.contains("*")
        }
        if let serviceStr = servicesVal as? String {
            return serviceStr == "CloudKit" || serviceStr == "*"
        }
        return false
    }

    public static func buildRecordFields(
        for event: MobileBroadcastEvent,
        transcodedM4A: Data?
    ) -> CueRecordFields {
        let boundedAudio = transcodedM4A.flatMap { data -> Data? in
            guard !data.isEmpty, data.count <= MobileBroadcastAudioTranscoder.maxEncodedBytes else {
                return nil
            }
            return data
        }

        let envelope = MobileBroadcastWireEnvelope(
            schemaVersion: event.schemaVersion,
            id: event.id,
            createdAtSecs: event.createdAtSecs,
            platform: event.platform,
            platformName: event.platformName,
            speakerLabel: event.speakerLabel,
            headline: event.headline,
            lead: event.lead,
            highlights: event.highlights,
            spokenScript: event.spokenScript,
            styleTitle: event.styleTitle,
            needsAttention: event.needsAttention,
            hasAudio: boundedAudio != nil
        )

        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        let envelopeJson = (try? encoder.encode(envelope)).map { String(decoding: $0, as: UTF8.self) } ?? "{}"

        var titleArgs = [envelopeJson]
        if let audio = boundedAudio {
            titleArgs.append(audio.base64EncodedString())
        }

        let rawExcerpt = event.lead.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            ? event.spokenScript
            : event.lead
        let body = truncateExcerpt(rawExcerpt, maxChars: maxBodyChars)

        return CueRecordFields(
            kind: event.needsAttention ? "question" : "other",
            nid: event.id,
            sid: "\(event.platform):\(event.speakerLabel)",
            rid: "v2-broadcast",
            sentAt: Date(timeIntervalSince1970: TimeInterval(event.createdAtSecs)),
            encryptedTitle: "\(event.speakerLabel) · \(event.headline)",
            encryptedSubtitle: "\(event.platformName) · \(event.styleTitle)",
            encryptedBody: body,
            encryptedSound: "default",
            encryptedTs: event.needsAttention,
            encryptedTitleArgs: titleArgs
        )
    }

    public static func truncateExcerpt(_ text: String, maxChars: Int) -> String {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.count > maxChars else { return trimmed }
        guard maxChars > 1 else { return String(trimmed.prefix(maxChars)) }
        return String(trimmed.prefix(maxChars - 1)) + "…"
    }

    public static func staleRecordIDsToSweep(
        records: [(id: CKRecord.ID, sentAt: Date)],
        now: Date = Date()
    ) -> [CKRecord.ID] {
        let sorted = records.sorted { $0.sentAt > $1.sentAt }
        let cutoff = now.addingTimeInterval(-maxRecordAgeSeconds)
        var stale: [CKRecord.ID] = []
        for (idx, item) in sorted.enumerated() {
            if idx >= maxRetainedRecords || item.sentAt < cutoff {
                stale.append(item.id)
            }
        }
        return stale
    }

    public func publish(_ events: [MobileBroadcastEvent]) {
        guard !events.isEmpty else { return }
        guard isAvailable else {
            onStatusChange(initialStatusText)
            return
        }
        Task.detached(priority: .utility) { [self] in
            for event in events {
                await self.publishSingle(event)
            }
        }
    }

    private func privateDatabase() -> CKDatabase? {
        guard isAvailable else { return nil }
        lock.lock()
        defer { lock.unlock() }
        if container == nil {
            container = CKContainer(identifier: Self.containerIdentifier)
        }
        return container?.privateCloudDatabase
    }

    private func isZonePrepared() -> Bool {
        lock.withLock { zonePrepared }
    }

    private func markZonePrepared() {
        lock.withLock { zonePrepared = true }
    }

    private func ensureZoneExists(in database: CKDatabase) async throws -> CKRecordZone.ID {
        let zoneID = CKRecordZone.ID(zoneName: Self.zoneName, ownerName: CKCurrentUserDefaultName)
        if isZonePrepared() {
            return zoneID
        }
        let zone = CKRecordZone(zoneID: zoneID)
        _ = try await database.save(zone)
        markZonePrepared()
        return zoneID
    }

    private func publishSingle(_ event: MobileBroadcastEvent) async {
        guard let database = privateDatabase() else { return }
        onStatusChange("正在同步至 iPhone…")

        let transcodedM4A: Data?
        if let rawB64 = event.audioRawBase64, let rawData = Data(base64Encoded: rawB64) {
            transcodedM4A = MobileBroadcastAudioTranscoder.transcodeToM4A(rawAudioData: rawData)
        } else {
            transcodedM4A = nil
        }

        let fields = Self.buildRecordFields(for: event, transcodedM4A: transcodedM4A)

        do {
            let zoneID = try await ensureZoneExists(in: database)
            let recordID = CKRecord.ID(
                recordName: "vb2-\(UUID().uuidString.lowercased())",
                zoneID: zoneID
            )
            let record = CKRecord(recordType: Self.recordType, recordID: recordID)
            record["kind"] = fields.kind as CKRecordValue
            record["nid"] = fields.nid as CKRecordValue
            record["sid"] = fields.sid as CKRecordValue
            record["rid"] = fields.rid as CKRecordValue
            record["sentAt"] = fields.sentAt as CKRecordValue

            record.encryptedValues["title"] = fields.encryptedTitle as NSString
            record.encryptedValues["subtitle"] = fields.encryptedSubtitle as NSString
            record.encryptedValues["body"] = fields.encryptedBody as NSString
            record.encryptedValues["sound"] = fields.encryptedSound as NSString
            record.encryptedValues["ts"] = NSNumber(value: fields.encryptedTs)
            record.encryptedValues["titleArgs"] = fields.encryptedTitleArgs as NSArray

            _ = try await database.save(record)
            let stamp = Self.timeFormatter.string(from: Date())
            let suffix = transcodedM4A != nil ? "（含语音）" : "（文本摘要）"
            onStatusChange("已发送至 iCloud · \(stamp) \(suffix)")

            await sweepOldRecords(in: database, zoneID: zoneID)
        } catch {
            Self.logger.error("CloudKit broadcast save failed: \(error.localizedDescription, privacy: .public)")
            onStatusChange("同步失败：\(error.localizedDescription)")
        }
    }

    private func sweepOldRecords(in database: CKDatabase, zoneID: CKRecordZone.ID) async {
        let query = CKQuery(recordType: Self.recordType, predicate: NSPredicate(value: true))
        query.sortDescriptors = [NSSortDescriptor(key: "sentAt", ascending: false)]
        do {
            let (matchResults, _) = try await database.records(
                matching: query,
                inZoneWith: zoneID,
                desiredKeys: ["sentAt"],
                resultsLimit: 100
            )
            var entries: [(id: CKRecord.ID, sentAt: Date)] = []
            for (recordID, result) in matchResults {
                if case .success(let record) = result {
                    let sentAt = (record["sentAt"] as? Date) ?? .distantPast
                    entries.append((id: recordID, sentAt: sentAt))
                }
            }
            let staleIDs = Self.staleRecordIDsToSweep(records: entries)
            guard !staleIDs.isEmpty else { return }
            _ = try await database.modifyRecords(saving: [], deleting: staleIDs)
        } catch {
            Self.logger.debug("CloudKit sweep skipped: \(error.localizedDescription, privacy: .public)")
        }
    }
}
