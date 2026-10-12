import AppKit
import CryptoKit
import SonoriAudio
import SonoriCore

/// Opt-in live acceptance with synthetic text and a disposable inbox.
@MainActor enum GrokAudioAcceptance {
    private static var ran = false
    static func run(model: AppModel) async {
        guard ProcessInfo.processInfo.arguments.contains("--grok-audio-smoke"), !ran else { return }
        ran = true
        let runID = UUID().uuidString
        var result: [String: Any] = ["runID": runID, "startedAt": Date().ISO8601Format(),
            "keyStorage": "environment-memory", "userListening": "unverified", "provider": "grok"]
        if let executable = Bundle.main.executableURL, let data = try? Data(contentsOf: executable) {
            result["executableSHA256"] = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        }
        do {
            let voices = try await model.voiceServices.grokVoices()
            result["availableVoices"] = voices.map(\.voiceID)
            guard voices.contains(where: { $0.voiceID == "helix" }) else { throw SpeechSynthesisFailure.configuration }
            var rows: [[String: Any]] = []
            for voice in ["helix", "eve"] {
                var agent = AgentProfile(id: AgentIdentity(source: "acceptance", accountScope: "isolated", stableAgentID: voice), name: "Sonori Grok 验收", voice: VoiceProfile(voiceID: voice, language: "zh-CN", provider: "grok"))
                agent.milestoneRule.alwaysRead = true
                try model.store.save(agent)
                try model.store.receive(Report(nativeID: voice, agent: agent.id, text: "这是 Sonori 的 Grok 声音测试。当前音色是 \(voice)。任务已经完成。", occurredAt: .now), historical: false)
                if model.store.snapshot.paused { model.player.togglePause() }
                model.player.pump()
                let deadline = Date().addingTimeInterval(90)
                while Date() < deadline, let report = model.store.snapshot.reports.first(where: { $0.nativeID == voice }), report.playback == .queued || report.playback == .playing {
                    try await Task.sleep(for: .milliseconds(100))
                }
                let report = model.store.snapshot.reports.first { $0.nativeID == voice }
                rows.append(["voice": voice, "playback": report?.playback.rawValue ?? "missing",
                    "actualProvider": report?.actualVoice?.provider ?? "none",
                    "actualVoice": report?.actualVoice?.voiceID ?? "none", "unreadPreserved": report?.isRead == false])
                model.player.stopAll()
            }
            result["playbackResults"] = rows
        } catch { result["failure"] = VoiceServices.message(error) }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("sonori-grok-acceptance-\(runID).json")
        if let data = try? JSONSerialization.data(withJSONObject: result, options: [.prettyPrinted, .sortedKeys]) { try? data.write(to: url, options: .atomic) }
        NSApp.terminate(nil)
    }
}
