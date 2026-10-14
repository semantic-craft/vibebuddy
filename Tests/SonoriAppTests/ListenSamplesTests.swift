import XCTest
import SonoriAudio
@testable import SonoriApp

private actor Calls {
    var items: [(VoiceProvider, String, String)] = []
    func add(_ p: VoiceProvider, _ k: String, _ t: String) { items.append((p, k, t)) }
}
private struct Stub: SpeechSynthesizer {
    let provider: VoiceProvider; let calls: Calls
    func synthesize(_ text: String, apiKey: String) async throws -> Data { await calls.add(provider, apiKey, text); return Data([7, 7]) }
}

@MainActor final class ListenSamplesTests: XCTestCase {
    func testParsesFlagAndLines() {
        XCTAssertEqual(ListenSamples.samplesPath(["Sonori", "--listen-samples", "/tmp/a.txt"]), "/tmp/a.txt")
        XCTAssertNil(ListenSamples.samplesPath(["Sonori", "--listen-samples"]))
        XCTAssertEqual(ListenSamples.lines("一句\n\n  two 2  \n"), ["一句", "two 2"])
    }

    func testSynthesizesEachLineWithGrokEveAndEdgeXiaoxiaoWithoutNetwork() async throws {
        let calls = Calls()
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("listen-test-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: folder) }
        var configs: [SpeechSynthesisConfiguration] = []
        let rows = await ListenSamples.synthesize(lines: ["甲", "乙"], into: folder, grokKey: "stub-key") { config in
            configs.append(config); return Stub(provider: config.provider, calls: calls)
        }
        XCTAssertEqual(rows.map { $0["file"] as? String }, ["grok-1.mp3", "grok-2.mp3", "edge-1.mp3", "edge-2.mp3"])
        XCTAssertTrue(rows.allSatisfy { $0["status"] as? String == "passed" })
        XCTAssertEqual(configs.map(\.voice), ["eve", "eve", "zh-CN-XiaoxiaoNeural", "zh-CN-XiaoxiaoNeural"])
        XCTAssertTrue(configs.allSatisfy { $0.language == .chinese })
        let items = await calls.items
        XCTAssertEqual(items.map(\.1), ["stub-key", "stub-key", "", ""])
        XCTAssertTrue(FileManager.default.fileExists(atPath: folder.appendingPathComponent("edge-2.mp3").path))
    }

    func testMissingGrokKeySkipsGrokButStillRunsEdge() async {
        let calls = Calls()
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("listen-test-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: folder) }
        let rows = await ListenSamples.synthesize(lines: ["甲"], into: folder, grokKey: nil) { Stub(provider: $0.provider, calls: calls) }
        XCTAssertEqual(rows.map { $0["status"] as? String }, ["skipped-no-key", "passed"])
        let providers = await calls.items.map(\.0)
        XCTAssertEqual(providers, [.edgeTTS])
    }
}
