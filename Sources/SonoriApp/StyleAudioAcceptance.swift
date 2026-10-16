import AppKit
import AVFoundation
import SonoriAudio
import SonoriCore

/// Opt-in live listening check (`--style-audio-acceptance`): each connected cloud voice reads its
/// style preview line, standard vs styled, through the real synthesizer path and plays it aloud.
/// Writes audio and a JSON result to a temp folder; never logs keys and never touches the inbox.
@MainActor enum StyleAudioAcceptance {
    private static var ran = false
    struct Case { let name: String; let provider: VoiceProvider; let voice: String; let language: String; let style: VoiceStyle }
    static let cases: [Case] = [
        .init(name: "gemini-ja-standard", provider: .gemini, voice: "Leda", language: "ja-JP", style: .standard),
        .init(name: "gemini-ja-coquettish", provider: .gemini, voice: "Leda", language: "ja-JP", style: .coquettish),
        .init(name: "gemini-ja-sultry", provider: .gemini, voice: "Leda", language: "ja-JP", style: .sultry),
        .init(name: "grok-ja-standard", provider: .grok, voice: "eve", language: "ja-JP", style: .standard),
        .init(name: "grok-ja-coquettish", provider: .grok, voice: "eve", language: "ja-JP", style: .coquettish),
        .init(name: "grok-ja-sultry", provider: .grok, voice: "eve", language: "ja-JP", style: .sultry),
        .init(name: "qwen-zh-coquettish", provider: .qwen, voice: "longanfengyue", language: "zh-CN", style: .coquettish),
        .init(name: "minimax-zh-sultry", provider: .minimax, voice: "Chinese (Mandarin)_News_Anchor", language: "zh-CN", style: .sultry),
        .init(name: "doubao-zh-serious", provider: .doubao, voice: "zh_female_vv_uranus_bigtts", language: "zh-CN", style: .serious),
        .init(name: "openai-en-serious", provider: .openai, voice: "marin", language: "en-US", style: .serious),
    ]
    static func run(model: AppModel) async {
        guard ProcessInfo.processInfo.arguments.contains("--style-audio-acceptance"), !ran else { return }
        ran = true
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("sonori-style-listen", isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        await model.voiceServices.refreshNow()
        var rows: [[String: Any]] = []
        for item in cases {
            var row: [String: Any] = ["case": item.name, "provider": item.provider.rawValue, "style": item.style.rawValue]
            guard model.voiceServices.configured.contains(item.provider) else { row["status"] = "skipped-not-connected"; rows.append(row); continue }
            var voice = VoiceProfile(voiceID: item.voice, language: item.language, provider: item.provider.rawValue)
            voice.style = item.style == .standard ? nil : item.style.rawValue
            let language = PlaybackController.voiceLanguage(item.language) ?? .chinese
            let text = (item.style == .standard ? VoiceStyle.coquettish : item.style).previewLine(language) ?? language.readAloudPreview
            let config = SpeechSynthesisConfiguration(provider: item.provider, model: "", voice: item.voice, language: language, style: item.style)
            row["effectiveVoice"] = config.effectiveVoice
            let started = Date()
            do {
                let settings = model.store.snapshot.voiceProviderSettings?[item.provider.rawValue] ?? VoiceProviderSettings()
                let data = try await model.voiceServices.synthesize(text, voice: voice, settings: settings)
                let file = folder.appendingPathComponent(item.name + (item.provider == .gemini ? ".wav" : ".mp3"))
                try data.write(to: file, options: .atomic)
                let player = try AVAudioPlayer(data: data)
                row["status"] = "passed"; row["bytes"] = data.count
                row["durationSeconds"] = (player.duration * 100).rounded() / 100
                row["latencySeconds"] = (Date().timeIntervalSince(started) * 10).rounded() / 10
                row["file"] = file.path
                player.play()   // The audible part of the check, on the Mac's current output.
                while player.isPlaying { try await Task.sleep(for: .milliseconds(100)) }
            } catch { row["status"] = "failed"; row["error"] = VoiceServices.message(error) }
            rows.append(row)
        }
        let result: [String: Any] = ["startedAt": Date().ISO8601Format(), "results": rows,
                                     "note": "Text is the style's own preview line; standard rows read the coquettish line plainly for comparison."]
        if let data = try? JSONSerialization.data(withJSONObject: result, options: [.prettyPrinted, .sortedKeys]) {
            try? data.write(to: folder.appendingPathComponent("result.json"), options: .atomic)
        }
        NSApp.terminate(nil)
    }
}
