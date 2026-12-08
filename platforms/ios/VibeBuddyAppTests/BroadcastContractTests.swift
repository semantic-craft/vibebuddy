import CloudKit
import Foundation
import Testing
@testable import VibeBuddyApp

@Suite("Broadcast Wire Contract & CloudKit Codec")
struct BroadcastContractTests {
    private func sampleEnvelope(
        id: String = "00000000-0000-4000-8000-000000000001",
        needsAttention: Bool = false,
        hasAudio: Bool = true
    ) -> V2BroadcastEnvelope {
        V2BroadcastEnvelope(
            schemaVersion: 2,
            id: id,
            createdAtSecs: 1_765_070_400,
            platform: "codex",
            platformName: "Codex",
            speakerLabel: "Architect",
            headline: "Checkout refactor complete",
            lead: "All 42 tests passed with zero regressions.",
            highlights: ["Added idempotency keys", "42 tests green"],
            spokenScript: "Codex finished refactoring the checkout service.",
            styleTitle: "Concise",
            needsAttention: needsAttention,
            hasAudio: hasAudio
        )
    }

    @Test("V2BroadcastEnvelope camelCase JSON round-trip")
    func envelopeJSONRoundTrip() throws {
        let original = sampleEnvelope()
        let jsonString = try original.encodeJSON()

        #expect(jsonString.contains("\"schemaVersion\":2"))
        #expect(jsonString.contains("\"createdAtSecs\":1765070400"))
        #expect(jsonString.contains("\"platformName\":\"Codex\""))
        #expect(jsonString.contains("\"speakerLabel\":\"Architect\""))
        #expect(jsonString.contains("\"spokenScript\":"))
        #expect(jsonString.contains("\"styleTitle\":\"Concise\""))
        #expect(jsonString.contains("\"needsAttention\":false"))
        #expect(jsonString.contains("\"hasAudio\":true"))

        let decoded = try V2BroadcastEnvelope.decodeJSON(jsonString)
        #expect(decoded == original)
    }

    @Test("V2BroadcastEnvelope rejects malformed JSON and invalid versions")
    func envelopeRejectsMalformedInputs() {
        #expect(throws: BroadcastContractError.invalidJSON) {
            _ = try V2BroadcastEnvelope.decodeJSON("{not valid json")
        }

        let missingFieldsJSON = #"{"schemaVersion":2,"id":"abc"}"#
        #expect(throws: BroadcastContractError.invalidJSON) {
            _ = try V2BroadcastEnvelope.decodeJSON(missingFieldsJSON)
        }

        let wrongVersionJSON = """
        {
          "schemaVersion": 1,
          "id": "abc",
          "createdAtSecs": 100,
          "platform": "codex",
          "platformName": "Codex",
          "speakerLabel": "Bot",
          "headline": "Done",
          "lead": "Lead",
          "highlights": [],
          "spokenScript": "Done",
          "styleTitle": "Brief",
          "needsAttention": false,
          "hasAudio": false
        }
        """
        #expect(throws: BroadcastContractError.unsupportedSchemaVersion(1)) {
            _ = try V2BroadcastEnvelope.decodeJSON(wrongVersionJSON)
        }

        let emptyHeadline = V2BroadcastEnvelope(
            schemaVersion: 2,
            id: "abc",
            createdAtSecs: 100,
            platform: "codex",
            platformName: "Codex",
            speakerLabel: "Bot",
            headline: "   ",
            lead: "Lead",
            highlights: [],
            spokenScript: "Script",
            styleTitle: "Brief",
            needsAttention: false,
            hasAudio: false
        )
        #expect(throws: BroadcastContractError.missingRequiredField("headline")) {
            _ = try emptyHeadline.validated()
        }
    }

    @Test("CloudKit Cue record encode and decode with base64 M4A payload")
    func cloudKitRecordRoundTripWithAudio() throws {
        let envelope = sampleEnvelope(needsAttention: true, hasAudio: true)
        let fakeM4A = Data([0x00, 0x00, 0x00, 0x20, 0x66, 0x74, 0x79, 0x70, 0x4D, 0x34, 0x41, 0x20])

        let record = try BroadcastRecordCodec.encode(envelope: envelope, audioData: fakeM4A)

        #expect(record.recordType == "Cue")
        #expect(record.recordID.zoneID.zoneName == "Cues")
        #expect(record["kind"] as? String == "question")
        #expect(record["nid"] as? String == envelope.id)
        #expect(record["sid"] as? String == "codex:Architect")
        #expect(record["rid"] as? String == "v2-broadcast")
        #expect(record["sentAt"] as? Date == Date(timeIntervalSince1970: TimeInterval(envelope.createdAtSecs)))

        let titleArgs = try #require(record.encryptedValues["titleArgs"] as? [String])
        #expect(titleArgs.count == 2)
        #expect(record.encryptedValues["sound"] as? String == "default")

        let decoded = try BroadcastRecordCodec.decode(record: record)
        #expect(decoded.envelope == envelope)
        #expect(decoded.audioData == fakeM4A)
        #expect(decoded.isTimeSensitive == true)
        #expect(decoded.notificationTitle == envelope.headline)
        #expect(decoded.notificationSubtitle == "Codex · Architect")
        #expect(decoded.notificationBody == envelope.lead)
    }

    @Test("CloudKit Cue record enforces 240,000 byte M4A cap on encode and decode")
    func audioCapEnforced() throws {
        let envelope = sampleEnvelope(needsAttention: false, hasAudio: true)
        let exactLimitData = Data(repeating: 0xAA, count: BroadcastWireConstants.maxAudioBytes)
        let encodedExact = try BroadcastRecordCodec.encode(envelope: envelope, audioData: exactLimitData)
        let decodedExact = try BroadcastRecordCodec.decode(record: encodedExact)
        #expect(decodedExact.audioData?.count == BroadcastWireConstants.maxAudioBytes)
        #expect(encodedExact["kind"] as? String == "other")

        let oversizedData = Data(repeating: 0xBB, count: BroadcastWireConstants.maxAudioBytes + 1)
        #expect(
            throws: BroadcastContractError.audioTooLarge(
                actual: BroadcastWireConstants.maxAudioBytes + 1,
                limit: BroadcastWireConstants.maxAudioBytes
            )
        ) {
            _ = try BroadcastRecordCodec.encode(envelope: envelope, audioData: oversizedData)
        }

        // Verify decode independently rejects oversized base64 audio
        let record = CKRecord(recordType: BroadcastWireConstants.recordType)
        record.encryptedValues["titleArgs"] = [
            try envelope.encodeJSON(),
            oversizedData.base64EncodedString()
        ] as CKRecordValue
        #expect(
            throws: BroadcastContractError.audioTooLarge(
                actual: BroadcastWireConstants.maxAudioBytes + 1,
                limit: BroadcastWireConstants.maxAudioBytes
            )
        ) {
            _ = try BroadcastRecordCodec.decode(record: record)
        }

        // Verify decode rejects invalid base64
        let badBase64Record = CKRecord(recordType: BroadcastWireConstants.recordType)
        badBase64Record.encryptedValues["titleArgs"] = [
            try envelope.encodeJSON(),
            "%%%not-base64%%%"
        ] as CKRecordValue
        #expect(throws: BroadcastContractError.invalidAudioBase64) {
            _ = try BroadcastRecordCodec.decode(record: badBase64Record)
        }
    }

    @Test("SharedBroadcastCache saves, loads sorted, and prunes past 20 items")
    func sharedCachePersistenceAndPruning() throws {
        let tempDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("vibebuddy-cache-test-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: tempDir) }

        let cache = SharedBroadcastCache(baseDirectory: tempDir)
        let sampleAudio = Data([0x01, 0x02, 0x03, 0x04])

        for i in 1...25 {
            let env = V2BroadcastEnvelope(
                schemaVersion: 2,
                id: "item-\(i)",
                createdAtSecs: Int64(1_765_070_000 + i * 10),
                platform: "codex",
                platformName: "Codex",
                speakerLabel: "Bot",
                headline: "Headline \(i)",
                lead: "Lead \(i)",
                highlights: [],
                spokenScript: "Script \(i)",
                styleTitle: "Brief",
                needsAttention: false,
                hasAudio: i == 25
            )
            _ = try cache.save(envelope: env, audioData: i == 25 ? sampleAudio : nil)
        }

        let loaded = cache.loadAll()
        #expect(loaded.count == BroadcastWireConstants.maxRetainedItems)
        #expect(loaded.first?.envelope.id == "item-25")
        #expect(loaded.first?.audioFileURL != nil)
        #expect(loaded.last?.envelope.id == "item-6")
    }
}
