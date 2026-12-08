import CloudKit
import Foundation

public enum BroadcastWireConstants {
    public static let containerIdentifier = "iCloud.com.vibebuddy.app"
    public static let appGroupIdentifier = "group.com.vibebuddy.app"
    public static let zoneName = "Cues"
    public static let recordType = "Cue"
    public static let routeIdentifier = "v2-broadcast"
    public static let supportedSchemaVersion = 2
    public static let maxAudioBytes = 240_000
    public static let maxRetainedItems = 20
    public static let otherSubscriptionID = "cue-other"
    public static let questionSubscriptionID = "cue-question"
    public static let notificationBroadcastIDKey = "vibebuddy_broadcast_id"
}

public enum CueKind: String, Codable, Sendable, Equatable {
    case other
    case question
}

public enum BroadcastContractError: Error, Equatable, Sendable {
    case unsupportedSchemaVersion(Int)
    case missingRequiredField(String)
    case invalidJSON
    case unexpectedRecordType(String)
    case missingTitleArgs
    case invalidAudioBase64
    case audioTooLarge(actual: Int, limit: Int)
}

public struct V2BroadcastEnvelope: Codable, Equatable, Sendable, Hashable {
    public let schemaVersion: Int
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

    public init(
        schemaVersion: Int = BroadcastWireConstants.supportedSchemaVersion,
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
        hasAudio: Bool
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
        self.hasAudio = hasAudio
    }

    public func validated() throws -> V2BroadcastEnvelope {
        guard schemaVersion == BroadcastWireConstants.supportedSchemaVersion else {
            throw BroadcastContractError.unsupportedSchemaVersion(schemaVersion)
        }
        if id.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            throw BroadcastContractError.missingRequiredField("id")
        }
        if headline.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            throw BroadcastContractError.missingRequiredField("headline")
        }
        if platform.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            throw BroadcastContractError.missingRequiredField("platform")
        }
        return self
    }

    public func encodeJSON() throws -> String {
        let validatedSelf = try validated()
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        let data = try encoder.encode(validatedSelf)
        guard let string = String(data: data, encoding: .utf8) else {
            throw BroadcastContractError.invalidJSON
        }
        return string
    }

    public static func decodeJSON(_ jsonString: String) throws -> V2BroadcastEnvelope {
        guard let data = jsonString.data(using: .utf8) else {
            throw BroadcastContractError.invalidJSON
        }
        return try decodeJSON(data)
    }

    public static func decodeJSON(_ data: Data) throws -> V2BroadcastEnvelope {
        let decoded: V2BroadcastEnvelope
        do {
            decoded = try JSONDecoder().decode(V2BroadcastEnvelope.self, from: data)
        } catch {
            throw BroadcastContractError.invalidJSON
        }
        return try decoded.validated()
    }
}

public enum BroadcastAudioSource: Equatable, Sendable, Hashable {
    case bundledResource(name: String)
    case cachedFile(URL)
    case inlineData(Data)
    case none
}

public struct BroadcastItem: Identifiable, Equatable, Sendable, Hashable {
    public let envelope: V2BroadcastEnvelope
    public var isPlayed: Bool
    public let isDemo: Bool
    public var audioSource: BroadcastAudioSource

    public init(
        envelope: V2BroadcastEnvelope,
        isPlayed: Bool = false,
        isDemo: Bool = false,
        audioSource: BroadcastAudioSource = .none
    ) {
        self.envelope = envelope
        self.isPlayed = isPlayed
        self.isDemo = isDemo
        self.audioSource = audioSource
    }

    public var id: String { envelope.id }
    public var createdAt: Date { Date(timeIntervalSince1970: TimeInterval(envelope.createdAtSecs)) }
    public var platform: String { envelope.platform }
    public var platformName: String { envelope.platformName }
    public var speakerLabel: String { envelope.speakerLabel }
    public var headline: String { envelope.headline }
    public var lead: String { envelope.lead }
    public var highlights: [String] { envelope.highlights }
    public var spokenScript: String { envelope.spokenScript }
    public var styleTitle: String { envelope.styleTitle }
    public var needsAttention: Bool { envelope.needsAttention }
    public var cueKind: CueKind { envelope.needsAttention ? .question : .other }

    public var hasPlayableAudio: Bool {
        switch audioSource {
        case .none:
            return false
        case .bundledResource, .cachedFile, .inlineData:
            return true
        }
    }
}

public struct DecodedBroadcastPayload: Equatable, Sendable {
    public let envelope: V2BroadcastEnvelope
    public let audioData: Data?
    public let notificationTitle: String
    public let notificationSubtitle: String
    public let notificationBody: String
    public let isTimeSensitive: Bool

    public init(
        envelope: V2BroadcastEnvelope,
        audioData: Data?,
        notificationTitle: String,
        notificationSubtitle: String,
        notificationBody: String,
        isTimeSensitive: Bool
    ) {
        self.envelope = envelope
        self.audioData = audioData
        self.notificationTitle = notificationTitle
        self.notificationSubtitle = notificationSubtitle
        self.notificationBody = notificationBody
        self.isTimeSensitive = isTimeSensitive
    }
}

public enum BroadcastRecordCodec {
    public static func cuesZoneID() -> CKRecordZone.ID {
        CKRecordZone.ID(zoneName: BroadcastWireConstants.zoneName, ownerName: CKCurrentUserDefaultName)
    }

    public static func encode(
        envelope: V2BroadcastEnvelope,
        audioData: Data? = nil,
        zoneID: CKRecordZone.ID = cuesZoneID()
    ) throws -> CKRecord {
        let validated = try envelope.validated()
        if let audioData, audioData.count > BroadcastWireConstants.maxAudioBytes {
            throw BroadcastContractError.audioTooLarge(
                actual: audioData.count,
                limit: BroadcastWireConstants.maxAudioBytes
            )
        }

        let recordID = CKRecord.ID(recordName: validated.id, zoneID: zoneID)
        let record = CKRecord(recordType: BroadcastWireConstants.recordType, recordID: recordID)

        let kind: CueKind = validated.needsAttention ? .question : .other
        record["kind"] = kind.rawValue as CKRecordValue
        record["nid"] = validated.id as CKRecordValue
        record["sid"] = "\(validated.platform):\(validated.speakerLabel)" as CKRecordValue
        record["rid"] = BroadcastWireConstants.routeIdentifier as CKRecordValue
        record["sentAt"] = Date(timeIntervalSince1970: TimeInterval(validated.createdAtSecs)) as CKRecordValue

        let subtitle = "\(validated.platformName) · \(validated.speakerLabel)"
        let body = validated.lead.isEmpty ? validated.spokenScript : validated.lead
        var titleArgs = [try validated.encodeJSON()]
        if let audioData, !audioData.isEmpty {
            titleArgs.append(audioData.base64EncodedString())
        }

        record.encryptedValues["title"] = validated.headline as CKRecordValue
        record.encryptedValues["subtitle"] = subtitle as CKRecordValue
        record.encryptedValues["body"] = body as CKRecordValue
        record.encryptedValues["sound"] = "default" as CKRecordValue
        record.encryptedValues["ts"] = NSNumber(value: validated.needsAttention)
        record.encryptedValues["titleArgs"] = titleArgs as CKRecordValue
        return record
    }

    public static func decode(record: CKRecord) throws -> DecodedBroadcastPayload {
        guard record.recordType == BroadcastWireConstants.recordType else {
            throw BroadcastContractError.unexpectedRecordType(record.recordType)
        }
        guard let titleArgs = record.encryptedValues["titleArgs"] as? [String],
              let envelopeJSON = titleArgs.first else {
            throw BroadcastContractError.missingTitleArgs
        }

        let envelope = try V2BroadcastEnvelope.decodeJSON(envelopeJSON)

        var decodedAudio: Data?
        if titleArgs.count >= 2, !titleArgs[1].isEmpty {
            guard let audioBytes = Data(base64Encoded: titleArgs[1]) else {
                throw BroadcastContractError.invalidAudioBase64
            }
            guard audioBytes.count <= BroadcastWireConstants.maxAudioBytes else {
                throw BroadcastContractError.audioTooLarge(
                    actual: audioBytes.count,
                    limit: BroadcastWireConstants.maxAudioBytes
                )
            }
            decodedAudio = audioBytes
        }

        let title = (record.encryptedValues["title"] as? String)
            .flatMap { $0.isEmpty ? nil : $0 } ?? envelope.headline
        let subtitle = (record.encryptedValues["subtitle"] as? String)
            .flatMap { $0.isEmpty ? nil : $0 } ?? "\(envelope.platformName) · \(envelope.speakerLabel)"
        let body = (record.encryptedValues["body"] as? String)
            .flatMap { $0.isEmpty ? nil : $0 } ?? (envelope.lead.isEmpty ? envelope.spokenScript : envelope.lead)

        let tsBool: Bool
        if let boolVal = record.encryptedValues["ts"] as? Bool {
            tsBool = boolVal
        } else if let numVal = record.encryptedValues["ts"] as? NSNumber {
            tsBool = numVal.boolValue
        } else {
            tsBool = envelope.needsAttention
        }

        return DecodedBroadcastPayload(
            envelope: envelope,
            audioData: decodedAudio,
            notificationTitle: title,
            notificationSubtitle: subtitle,
            notificationBody: body,
            isTimeSensitive: tsBool
        )
    }
}
