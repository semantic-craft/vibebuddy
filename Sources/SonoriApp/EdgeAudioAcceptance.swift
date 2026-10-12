import AppKit
import CryptoKit
import SonoriCore

/// Explicit, isolated host acceptance. Uses a fresh inbox and MemoryVoiceCredentials;
/// never monitors sources, touches the user's inbox, or requests a stored key.
@MainActor enum EdgeAudioAcceptance {
    private static var ran = false
    static func run(model: AppModel) async {
        guard ProcessInfo.processInfo.arguments.contains("--edge-audio-smoke"), !ran else { return }
        ran = true
        let runID = UUID().uuidString
        var result: [String: Any] = ["runID": runID, "startedAt": Date().ISO8601Format(),
            "keyStorage": "empty-memory", "userListening": "unverified", "provider": "edgeTTS"]
        if let executable = Bundle.main.executableURL, let data = try? Data(contentsOf: executable) {
            result["executableSHA256"] = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        }
        do {
            let agent = AgentProfile(id: AgentIdentity(source: "acceptance", accountScope: "isolated", stableAgentID: "edge"), name: "Sonori 验收", voice: VoiceProfile(voiceID: "zh-CN-XiaoxiaoNeural", language: "zh-CN", provider: "edgeTTS"))
            try model.store.save(agent)
            try model.store.receive(Report(nativeID: "edge-m3", agent: agent.id, text: "这是免 Key 声音试听。阵容和历史收件箱已保留。", occurredAt: .now), historical: false)
            model.player.togglePause()
            let deadline = Date().addingTimeInterval(60)
            while Date() < deadline, let report = model.store.snapshot.reports.first, report.playback == .queued || report.playback == .playing {
                try await Task.sleep(for: .milliseconds(100))
            }
            let report = model.store.snapshot.reports.first
            result["playback"] = report?.playback.rawValue
            result["actualProvider"] = report?.actualVoice?.provider
            result["failure"] = report?.failure
            result["unreadPreserved"] = report?.isRead == false
            model.player.stopAll()
        } catch { result["failure"] = "Isolated acceptance failed" }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("sonori-m3-edge-acceptance-\(runID).json")
        if let data = try? JSONSerialization.data(withJSONObject: result, options: [.prettyPrinted, .sortedKeys]) { try? data.write(to: url, options: .atomic) }
        NSApp.terminate(nil)
    }
}
