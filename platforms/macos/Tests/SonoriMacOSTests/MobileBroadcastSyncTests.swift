import CloudKit
import Foundation
import XCTest
@testable import SonoriMacOS

final class MobileBroadcastSyncTests: XCTestCase {
    private func makeSyntheticPcmWav(sampleRate: UInt32 = 24_000, durationSeconds: Double = 1.0) -> Data {
        let numChannels: UInt16 = 1
        let bitsPerSample: UInt16 = 16
        let numSamples = Int(Double(sampleRate) * durationSeconds)
        let dataSize = UInt32(numSamples * Int(numChannels) * Int(bitsPerSample / 8))
        let byteRate = sampleRate * UInt32(numChannels) * UInt32(bitsPerSample / 8)
        let blockAlign = numChannels * (bitsPerSample / 8)
        let chunkSize = 36 + dataSize

        var wav = Data()
        func appendLE<T: FixedWidthInteger>(_ value: T) {
            var v = value.littleEndian
            withUnsafeBytes(of: &v) { wav.append(contentsOf: $0) }
        }

        wav.append(contentsOf: "RIFF".utf8)
        appendLE(chunkSize)
        wav.append(contentsOf: "WAVE".utf8)
        wav.append(contentsOf: "fmt ".utf8)
        appendLE(UInt32(16))
        appendLE(UInt16(1))
        appendLE(numChannels)
        appendLE(sampleRate)
        appendLE(byteRate)
        appendLE(blockAlign)
        appendLE(bitsPerSample)
        wav.append(contentsOf: "data".utf8)
        appendLE(dataSize)

        for i in 0..<numSamples {
            let phase = 2.0 * Double.pi * 440.0 * Double(i) / Double(sampleRate)
            let sample = Int16(sin(phase) * 10_000.0)
            appendLE(sample)
        }
        return wav
    }

    func testTranscodeSyntheticPcmWavToCompactValidM4A() throws {
        let wav = makeSyntheticPcmWav(sampleRate: 24_000, durationSeconds: 1.0)
        XCTAssertGreaterThan(wav.count, 40_000)

        let m4a = try XCTUnwrap(MobileBroadcastAudioTranscoder.transcodeToM4A(rawAudioData: wav))
        XCTAssertGreaterThan(m4a.count, 100)
        XCTAssertLessThanOrEqual(m4a.count, MobileBroadcastAudioTranscoder.maxEncodedBytes)
        XCTAssertLessThan(m4a.count, wav.count, "24 kbps AAC M4A should be much smaller than raw PCM WAV")

        let ftyp = String(decoding: m4a.subdata(in: 4..<8), as: UTF8.self)
        XCTAssertEqual(ftyp, "ftyp")

        XCTAssertNil(MobileBroadcastAudioTranscoder.transcodeToM4A(rawAudioData: Data()))
        XCTAssertNil(MobileBroadcastAudioTranscoder.transcodeToM4A(rawAudioData: Data("not-audio".utf8)))
    }

    func testBuildRecordFieldsMatchesProductionCloudKitWireContract() throws {
        let longLead = String(repeating: "测", count: 260)
        let event = MobileBroadcastEvent(
            schemaVersion: 2,
            id: "evt-42",
            createdAtSecs: 1_760_000_500,
            platform: "codex",
            platformName: "Codex",
            speakerLabel: "vibebuddy",
            headline: "需要你拍板发布方案",
            lead: longLead,
            highlights: ["全量测试通过", "等待确认"],
            spokenScript: "请确认是否立即发布。",
            styleTitle: "高管批阅",
            needsAttention: true,
            audioRawBase64: nil
        )

        let sampleM4A = Data([0x00, 0x00, 0x00, 0x18, 0x66, 0x74, 0x79, 0x70])
        let withAudio = CloudKitBroadcastPublisher.buildRecordFields(for: event, transcodedM4A: sampleM4A)
        XCTAssertEqual(withAudio.kind, "question")
        XCTAssertEqual(withAudio.nid, "evt-42")
        XCTAssertEqual(withAudio.sid, "codex:vibebuddy")
        XCTAssertEqual(withAudio.rid, "v2-broadcast")
        XCTAssertEqual(withAudio.sentAt, Date(timeIntervalSince1970: 1_760_000_500))
        XCTAssertEqual(withAudio.encryptedTitle, "vibebuddy · 需要你拍板发布方案")
        XCTAssertEqual(withAudio.encryptedSubtitle, "Codex · 高管批阅")
        XCTAssertEqual(withAudio.encryptedBody.count, 240)
        XCTAssertTrue(withAudio.encryptedBody.hasSuffix("…"))
        XCTAssertEqual(withAudio.encryptedSound, "default")
        XCTAssertTrue(withAudio.encryptedTs)
        XCTAssertEqual(withAudio.encryptedTitleArgs.count, 2)
        XCTAssertEqual(withAudio.encryptedTitleArgs[1], sampleM4A.base64EncodedString())

        let envelope = try JSONDecoder().decode(
            MobileBroadcastWireEnvelope.self,
            from: Data(withAudio.encryptedTitleArgs[0].utf8)
        )
        XCTAssertEqual(envelope.schemaVersion, 2)
        XCTAssertEqual(envelope.id, "evt-42")
        XCTAssertTrue(envelope.hasAudio)
        XCTAssertEqual(envelope.highlights, ["全量测试通过", "等待确认"])

        // Non-attention event without audio (or oversized audio > 240KB) omits titleArgs[1].
        let calmEvent = MobileBroadcastEvent(
            schemaVersion: 2,
            id: "evt-43",
            createdAtSecs: 1_760_000_600,
            platform: "antigravity",
            platformName: "Antigravity",
            speakerLabel: "sonori",
            headline: "构建完成",
            lead: "",
            highlights: [],
            spokenScript: "所有检查均已通过。",
            styleTitle: "标准",
            needsAttention: false
        )
        let oversized = Data(repeating: 0xAB, count: MobileBroadcastAudioTranscoder.maxEncodedBytes + 1)
        let withoutAudio = CloudKitBroadcastPublisher.buildRecordFields(for: calmEvent, transcodedM4A: oversized)
        XCTAssertEqual(withoutAudio.kind, "other")
        XCTAssertFalse(withoutAudio.encryptedTs)
        XCTAssertEqual(withoutAudio.encryptedBody, "所有检查均已通过。")
        XCTAssertEqual(withoutAudio.encryptedTitleArgs.count, 1)

        let calmEnvelope = try JSONDecoder().decode(
            MobileBroadcastWireEnvelope.self,
            from: Data(withoutAudio.encryptedTitleArgs[0].utf8)
        )
        XCTAssertFalse(calmEnvelope.hasAudio)
    }

    func testSweepSelectsRecordsOlderThan24HoursOrBeyondNewest20() {
        let now = Date(timeIntervalSince1970: 1_760_100_000)
        let zone = CKRecordZone.ID(zoneName: CloudKitBroadcastPublisher.zoneName, ownerName: CKCurrentUserDefaultName)
        var records: [(id: CKRecord.ID, sentAt: Date)] = []

        for idx in 0..<25 {
            let id = CKRecord.ID(recordName: "recent-\(idx)", zoneID: zone)
            let sentAt = now.addingTimeInterval(TimeInterval(-idx * 60))
            records.append((id: id, sentAt: sentAt))
        }
        let expiredId = CKRecord.ID(recordName: "expired-old", zoneID: zone)
        records.append((id: expiredId, sentAt: now.addingTimeInterval(-(24 * 60 * 60 + 10))))

        let stale = Set(CloudKitBroadcastPublisher.staleRecordIDsToSweep(records: records, now: now).map(\.recordName))
        XCTAssertTrue(stale.contains("expired-old"))
        XCTAssertEqual(stale.count, 6)
        for idx in 0..<20 {
            XCTAssertFalse(stale.contains("recent-\(idx)"))
        }
        for idx in 20..<25 {
            XCTAssertTrue(stale.contains("recent-\(idx)"))
        }
    }

    func testUnentitledOrIsolatedPublisherNeverTouchesCKContainer() {
        XCTAssertFalse(CloudKitBroadcastPublisher.hasRequiredCloudKitEntitlements())
        let publisher = CloudKitBroadcastPublisher(isIsolated: true)
        XCTAssertFalse(publisher.isAvailable)
        publisher.publish([
            MobileBroadcastEvent(
                id: "safe-1",
                createdAtSecs: 1_760_000_000,
                platform: "codex",
                platformName: "Codex",
                speakerLabel: "VibeBuddy",
                headline: "Test",
                lead: "Safe",
                highlights: [],
                spokenScript: "Safe",
                styleTitle: "标准",
                needsAttention: false
            )
        ])
    }

    @MainActor
    func testBridgeSendTestMobileBroadcastAndDrainRoundtrip() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test"]}"#)
        defer { bridge.shutdown() }

        XCTAssertFalse(bridge.mobileSyncStore.value.isAvailable)
        XCTAssertTrue(bridge.drainMobileBroadcasts().isEmpty)

        bridge.send(.sendTestMobileBroadcast)
        let drained = bridge.drainMobileBroadcasts()
        XCTAssertEqual(drained.count, 1)
        XCTAssertEqual(drained[0].schemaVersion, 2)
        XCTAssertEqual(drained[0].speakerLabel, "VibeBuddy")
        XCTAssertTrue(bridge.drainMobileBroadcasts().isEmpty)
    }
}
