import AppKit
import AVFoundation
import SonoriAudio
import SonoriCore

/// Opt-in live check (`--live-chain-acceptance <report file>`), isolated inbox and defaults.
/// 1) one minimal request per key (Qwen, Gemini, Grok) using Sonori's own Keychain entries;
/// 2) the report text in the file → Qwen summary → Grok (eve) synthesis → played aloud once.
/// Keys are never logged; results go to `$TMPDIR/sonori-live-chain-<run>/result.json`.
@MainActor enum LiveChainAcceptance {
    static let flag = "--live-chain-acceptance"
    /// Test-only switch for this run: the Qwen attempt fails with `rejected` before any request,
    /// so the real Gemini fallback path is exercised. Keychain and settings are untouched.
    static let injectQwenFailureFlag = "--inject-qwen-failure"

    /// Chain summary through the production router (Qwen first, Gemini only after a Qwen error).
    /// Returns the text and which provider actually produced it.
    static func routedSummary(_ text: String, qwenKey: String?, geminiKey: String?, injectQwenFailure: Bool,
                              generate: @escaping @Sendable (String, TextServiceSettings, String) async throws -> String = { text, service, key in
                                  var reading = ReadingSettings(); reading.summary = true
                                  return try await ReportTextService().generate(text: text, reading: reading, service: service, key: key).text
                              }) async throws -> (text: String, provider: String, fallbackReason: String?) {
        var service = TextServiceSettings(); service.provider = .qwen; service.endpoint = SummaryProvider.qwen.endpoint
        service.model = SummaryProvider.qwen.models[0]
        let result = try await SummaryRouting.generate(service: service) { selected in
            let isQwen = selected.provider == .qwen
            if isQwen, injectQwenFailure { throw TextProcessingFailure.rejected }
            guard let key = isQwen ? qwenKey : geminiKey else { throw TextProcessingFailure.missingKey }
            let text = try await generate(text, selected, key)
            return ProcessedText(text: text, settings: ReadingSettings(), model: selected.provider?.rawValue ?? "custom")
        }
        return (result.text, result.model, result.fallbackReason)
    }

    static func reportPath(_ arguments: [String]) -> String? {
        guard let index = arguments.firstIndex(of: flag), arguments.indices.contains(index + 1) else { return nil }
        return arguments[index + 1]
    }

    static func errorType(_ error: Error) -> String {
        if let e = error as? TextProcessingFailure { return e.rawValue }
        if let e = error as? SpeechSynthesisFailure { return String(describing: e) }
        return String(describing: type(of: error))
    }

    static func summarize(_ text: String, provider: SummaryProvider, key: String) async throws -> String {
        var service = TextServiceSettings(); service.provider = provider; service.endpoint = provider.endpoint
        service.model = provider.models[0]
        var reading = ReadingSettings(); reading.summary = true
        return try await ReportTextService().generate(text: text, reading: reading, service: service, key: key).text
    }

    static func grok(_ text: String, key: String) async throws -> Data {
        let config = SpeechSynthesisConfiguration(provider: .grok, model: SpeechSynthesis.support(.grok)?.defaultModel ?? "",
                                                  voice: "eve", language: .chinese)
        guard let synth = SpeechSynthesis.synthesizer(config) else { throw SpeechSynthesisFailure.configuration }
        return try await synth.synthesize(text, apiKey: key)
    }

    static func run() async {
        guard let path = reportPath(ProcessInfo.processInfo.arguments) else { return }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("sonori-live-chain-\(UUID().uuidString)", isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var result: [String: Any] = ["startedAt": Date().ISO8601Format(), "keySource": "Sonori 钥匙串"]
        let creds = KeychainVoiceCredentials()
        func key(_ p: VoiceProvider) async -> String? { (try? await creds.read(p)).flatMap { $0 }.flatMap { $0.isEmpty ? nil : $0 } }
        let qwen = await key(.qwen)
        let gemini = await key(.gemini)
        let grokKey = await key(.grok)
        let ping = "测试：任务已完成，测试通过。"
        var keys: [String: String] = [:]
        for (name, provider, k) in [("qwen", SummaryProvider.qwen, qwen), ("gemini", SummaryProvider.gemini, gemini)] {
            guard let k else { keys[name] = "不可用 · missingKey"; continue }
            do { _ = try await summarize(ping, provider: provider, key: k); keys[name] = "可用" }
            catch { keys[name] = "不可用 · \(errorType(error))" }
        }
        if let grokKey {
            do { _ = try await grok("好", key: grokKey); keys["grok"] = "可用" } catch { keys["grok"] = "不可用 · \(errorType(error))" }
        } else { keys["grok"] = "不可用 · missingKey" }
        result["keys"] = keys

        var chain: [String: Any] = [:]
        do {
            guard let report = try? String(contentsOfFile: path, encoding: .utf8), !report.isEmpty else { throw TextProcessingFailure.configuration }
            chain["reportChars"] = report.count
            let t0 = Date()
            let routed = try await routedSummary(report, qwenKey: qwen, geminiKey: gemini,
                injectQwenFailure: ProcessInfo.processInfo.arguments.contains(injectQwenFailureFlag))
            let summary = routed.text
            chain["summaryProvider"] = routed.provider; chain["fallbackReason"] = routed.fallbackReason ?? NSNull()
            chain["injectedQwenFailure"] = ProcessInfo.processInfo.arguments.contains(injectQwenFailureFlag)
            chain["summaryChars"] = summary.count
            chain["summary"] = summary; chain["summarySeconds"] = (Date().timeIntervalSince(t0) * 10).rounded() / 10
            guard let grokKey else { throw SpeechSynthesisFailure.configuration }
            let t1 = Date()
            let audio = try await grok(summary, key: grokKey)
            try audio.write(to: folder.appendingPathComponent("summary-grok-eve.mp3"))
            chain["audioBytes"] = audio.count; chain["ttsSeconds"] = (Date().timeIntervalSince(t1) * 10).rounded() / 10
            let player = try AVAudioPlayer(data: audio)
            chain["audioDuration"] = (player.duration * 10).rounded() / 10
            guard player.play() else { throw SpeechSynthesisFailure.configuration }
            while player.isPlaying { try await Task.sleep(for: .milliseconds(200)) }
            chain["playback"] = "played"; chain["userListening"] = "unverified"
            chain["status"] = "passed"
        } catch {
            chain["status"] = "failed"; chain["error"] = errorType(error)
        }
        result["chain"] = chain
        if let data = try? JSONSerialization.data(withJSONObject: result, options: [.prettyPrinted, .sortedKeys]) {
            try? data.write(to: folder.appendingPathComponent("result.json"), options: .atomic)
            FileHandle.standardOutput.write(Data((folder.path + "\n").utf8))
        }
        NSApp.terminate(nil)
    }
}
