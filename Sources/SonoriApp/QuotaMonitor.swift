import AVFoundation
import SonoriCore

/// Collects quota on the Mac and speaks once below 10%. Hidden setting `quotaAlertsEnabled`, default on.
@MainActor final class QuotaMonitor {
    static let interval: TimeInterval = 300
    static let stateKey = "quotaAlertState"
    static let enabledKey = "quotaAlertsEnabled"
    private(set) var readings: [QuotaReading] = []
    private var lastRun: Date?
    private var running = false
    private let synth = AVSpeechSynthesizer()
    private let codexSessions: URL
    private let defaults: UserDefaults

    init(home: URL, defaults: UserDefaults = ShellPreferences.runtimeDefaults) {
        codexSessions = home.appendingPathComponent(".codex/sessions")
        self.defaults = defaults
    }

    var enabled: Bool { defaults.object(forKey: Self.enabledKey) as? Bool ?? true }

    /// Quiet hours: skip entirely so nothing counts as "already alerted"; re-checked afterwards.
    func tick(now: Date, quiet: Bool) {
        guard !quiet, !running, lastRun.map({ now.timeIntervalSince($0) >= Self.interval }) ?? true else { return }
        lastRun = now; running = true
        let root = codexSessions
        Task { [weak self] in
            let codex = await Task.detached { CodexQuotaReader.read(sessionsRoot: root, now: now) }.value
            guard let self else { return }
            self.running = false
            self.readings = [codex].compactMap { $0 }
            var tracker = self.loadTracker()
            let announce = tracker.evaluate(self.readings, enabled: self.enabled)
            self.saveTracker(tracker)
            for r in announce { self.speak(QuotaAlertTracker.message(r)) }
        }
    }

    private func speak(_ text: String) {
        let u = AVSpeechUtterance(string: text)
        u.voice = AVSpeechSynthesisVoice(language: "zh-CN")
        synth.speak(u)
    }

    private func loadTracker() -> QuotaAlertTracker {
        defaults.data(forKey: Self.stateKey).flatMap { try? JSONDecoder().decode(QuotaAlertTracker.self, from: $0) } ?? QuotaAlertTracker()
    }
    private func saveTracker(_ t: QuotaAlertTracker) {
        if let d = try? JSONEncoder().encode(t) { defaults.set(d, forKey: Self.stateKey) }
    }
}
