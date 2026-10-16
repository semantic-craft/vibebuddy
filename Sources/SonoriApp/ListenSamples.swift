import AppKit
import SonoriAudio

/// Opt-in listening helper (`--listen-samples <file>`): every non-empty line of
/// the file is synthesized once by Grok (`eve`, Chinese) and once by Edge
/// (Xiaoxiao), and saved as mp3 under `$TMPDIR/sonori-listen-<run>/`. Nothing
/// is played, written to the inbox or saved to settings. Running the flag is
/// the user's consent to send these lines to both vendors. Grok's key comes
/// from Sonori's own Keychain entry and is never logged.
@MainActor enum ListenSamples {
    static let flag = "--listen-samples"
    struct Voice: Equatable { let name: String; let provider: VoiceProvider; let voice: String }
    static let voices: [Voice] = [
        .init(name: "grok", provider: .grok, voice: "eve"),
        .init(name: "edge", provider: .edgeTTS, voice: "zh-CN-XiaoxiaoNeural"),
    ]

    static func samplesPath(_ arguments: [String]) -> String? {
        guard let index = arguments.firstIndex(of: flag), arguments.indices.contains(index + 1) else { return nil }
        return arguments[index + 1]
    }

    static func lines(_ text: String) -> [String] {
        text.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    }

    /// Testable core: one row per voice and line. A missing Grok key skips
    /// Grok rows instead of failing Edge.
    static func synthesize(lines: [String], into folder: URL, grokKey: String?,
                           make: (SpeechSynthesisConfiguration) -> (any SpeechSynthesizer)? = SpeechSynthesis.synthesizer) async -> [[String: Any]] {
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var rows: [[String: Any]] = []
        for voice in voices {
            for (index, line) in lines.enumerated() {
                let name = "\(voice.name)-\(index + 1).mp3"
                var row: [String: Any] = ["file": name, "provider": voice.provider.rawValue, "voice": voice.voice]
                let key = voice.provider.requiresApiKey ? (grokKey ?? "") : ""
                if voice.provider.requiresApiKey, key.isEmpty { row["status"] = "skipped-no-key"; rows.append(row); continue }
                let config = SpeechSynthesisConfiguration(provider: voice.provider, model: SpeechSynthesis.support(voice.provider)?.defaultModel ?? "",
                                                          voice: voice.voice, language: .chinese)
                do {
                    guard let synthesizer = make(config) else { throw SpeechSynthesisFailure.configuration }
                    let data = try await synthesizer.synthesize(line, apiKey: key)
                    try data.write(to: folder.appendingPathComponent(name), options: .atomic)
                    row["status"] = "passed"; row["bytes"] = data.count
                } catch { row["status"] = "failed"; row["error"] = VoiceServices.message(error) }
                rows.append(row)
            }
        }
        return rows
    }

    static func run() async {
        guard let path = samplesPath(ProcessInfo.processInfo.arguments) else { return }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("sonori-listen-\(UUID().uuidString)", isDirectory: true)
        var result: [String: Any] = ["startedAt": Date().ISO8601Format(), "folder": folder.path, "userListening": "unverified"]
        if let text = try? String(contentsOfFile: path, encoding: .utf8), !lines(text).isEmpty {
            let key = try? await KeychainVoiceCredentials().read(.grok)
            result["results"] = await synthesize(lines: lines(text), into: folder, grokKey: key ?? nil)
        } else {
            result["failure"] = "Samples file is missing or empty"
        }
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        if let data = try? JSONSerialization.data(withJSONObject: result, options: [.prettyPrinted, .sortedKeys]) {
            try? data.write(to: folder.appendingPathComponent("result.json"), options: .atomic)
            FileHandle.standardOutput.write(Data((folder.path + "\n").utf8))
        }
        NSApp.terminate(nil)
    }
}
