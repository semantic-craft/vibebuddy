import AVFoundation
import Combine
import SonoriCore

/// Collects quota on the Mac and speaks once below 10%. Hidden setting `quotaAlertsEnabled`, default on.
@MainActor final class QuotaMonitor: ObservableObject {
    static let interval: TimeInterval = 300
    static let stateKey = "quotaAlertState"
    static let enabledKey = "quotaAlertsEnabled"
    @Published private(set) var readings: [QuotaReading] = []
    @Published private(set) var zcodeReadings: [QuotaReading] = []
    @Published private(set) var zcodeStatus = "尚未连接额度服务"
    @Published private(set) var zcodeRefreshing = false
    @Published private(set) var zcodeConfigured = false
    @Published private(set) var zcodeMutating = false
    private var quotaTask: Task<Void, Never>?
    private var generation = UUID()
    private var quiet = false
    private let credentials: TextServiceCredentials
    private let isolated: Bool
    private let home: URL
    var zcodeUsesClient: Bool { defaults.bool(forKey: "zcodeQuotaUsesClient") }
    var zcodeRegion: ZCodeQuotaRegion { ZCodeQuotaRegion(rawValue: defaults.string(forKey: "zcodeQuotaRegion") ?? "") ?? .bigmodel }
    private var lastRun: Date?
    private var running = false
    private let synth = AVSpeechSynthesizer()
    private let codexSessions: URL
    private let defaults: UserDefaults

    init(home: URL, defaults: UserDefaults = ShellPreferences.runtimeDefaults, credentials: TextServiceCredentials? = nil) {
        self.home = home
        codexSessions = home.appendingPathComponent(".codex/sessions")
        self.defaults = defaults
        isolated = VerificationRuntime.isIsolated(ProcessInfo.processInfo.arguments)
        self.credentials = credentials ?? TextServiceCredentials.live()
        zcodeConfigured = defaults.bool(forKey: "zcodeQuotaEnabled")
    }

    var enabled: Bool { defaults.object(forKey: Self.enabledKey) as? Bool ?? true }

    /// Quiet hours: skip entirely so nothing counts as "already alerted"; re-checked afterwards.
    func tick(now: Date, quiet: Bool) {
        self.quiet = quiet
        guard !quiet, !running, lastRun.map({ now.timeIntervalSince($0) >= Self.interval }) ?? true else { return }
        lastRun = now; running = true
        refreshZCode()
        let root = codexSessions
        Task { [weak self] in
            let codex = await Task.detached { CodexQuotaReader.read(sessionsRoot: root, now: now) }.value
            guard let self else { return }
            self.running = false
            self.readings = [codex].compactMap { $0 }
            var tracker = self.loadTracker()
            let announce = tracker.evaluate(self.readings, enabled: self.enabled && !self.quiet)
            self.saveTracker(tracker)
            for r in announce { self.speak(QuotaAlertTracker.message(r)) }
        }
    }

    func configureZCode(region: ZCodeQuotaRegion, key: String) async {
        guard !zcodeMutating else { return }
        let key = key.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !key.isEmpty, !key.contains("\n"), !key.contains("\r") else { return }
        zcodeMutating = true; zcodeStatus = "正在更新密钥，请处理系统授权…"
        defer { zcodeMutating = false }
        do {
            try await credentials.save(key, id: region.credentialID)
            defaults.set(false, forKey: "zcodeQuotaUsesClient")
            generation = UUID(); quotaTask?.cancel(); zcodeRefreshing = false; zcodeReadings = []
            var tracker = loadTracker(); tracker.reset(provider: "zcode"); saveTracker(tracker)
            defaults.set(region.rawValue, forKey: "zcodeQuotaRegion")
            defaults.set(true, forKey: "zcodeQuotaEnabled"); zcodeConfigured = true
            refreshZCode()
        } catch { zcodeStatus = "密钥未保存，请重试" }
    }
    func connectZCodeClient(region: ZCodeQuotaRegion) {
        guard !zcodeMutating else { return }
        generation = UUID(); quotaTask?.cancel(); zcodeRefreshing = false; zcodeReadings = []
        var tracker = loadTracker(); tracker.reset(provider: "zcode"); saveTracker(tracker)
        defaults.set(region.rawValue, forKey: "zcodeQuotaRegion")
        defaults.set(true, forKey: "zcodeQuotaUsesClient")
        defaults.set(true, forKey: "zcodeQuotaEnabled"); zcodeConfigured = true
        refreshZCode()
    }
    func useSavedZCodeKey(region: ZCodeQuotaRegion) {
        guard !zcodeMutating else { return }
        generation = UUID(); quotaTask?.cancel(); zcodeRefreshing = false; zcodeReadings = []
        defaults.set(region.rawValue, forKey: "zcodeQuotaRegion")
        defaults.set(false, forKey: "zcodeQuotaUsesClient")
        defaults.set(true, forKey: "zcodeQuotaEnabled"); zcodeConfigured = true
        refreshZCode()
    }
    func disconnectZCode() async {
        guard !zcodeMutating else { return }
        zcodeMutating = true; zcodeStatus = "正在删除密钥，请处理系统授权…"
        defer { zcodeMutating = false }
        do {
            for region in ZCodeQuotaRegion.allCases { try await credentials.remove(region.credentialID) }
            generation = UUID(); quotaTask?.cancel(); zcodeRefreshing = false
            defaults.set(false, forKey: "zcodeQuotaEnabled"); zcodeConfigured = false
            zcodeReadings = []; zcodeStatus = "已断开额度服务"
        } catch { zcodeStatus = "密钥未能移除，请重试" }
    }
    func refreshZCode() {
        guard zcodeConfigured else { return }
        guard !isolated else { zcodeStatus = "隔离验收不请求真实额度"; return }
        quotaTask?.cancel()
        let revision = UUID(); generation = revision
        let region = zcodeRegion
        let usesClient = zcodeUsesClient
        let home = self.home
        zcodeRefreshing = true
        quotaTask = Task { [weak self] in
            let configuration = URLSessionConfiguration.ephemeral
            configuration.httpShouldSetCookies = false
            let session = URLSession(configuration: configuration, delegate: QuotaNoRedirect(), delegateQueue: nil)
            defer { session.invalidateAndCancel() }
            do {
                let readings: [QuotaReading]
                var source = "手动配置"
                if usesClient {
                    do {
                        readings = try await ZCodeLoginQuota.fetch(home: home, region: region, session: session)
                        source = "ZCode 已有登录"
                    } catch ZCodeLoginQuota.Failure.loginRequired {
                        let key = try ZCodeClientKey.read(home: home, region: region)
                        readings = try await ZCodeQuota.fetch(region: region, key: key, session: session)
                        source = "ZCode 客户端 API Key"
                    }
                } else {
                    // The stored-key read runs on a worker queue with a timeout (#156):
                    // awaiting it suspends this task instead of holding the main actor.
                    guard let key = try await self?.credentials.read(region.credentialID), !key.isEmpty else { throw ZCodeClientKey.Failure.unavailable }
                    readings = try await ZCodeQuota.fetch(region: region, key: key, session: session)
                }
                guard let self, self.generation == revision, !Task.isCancelled else { return }
                self.zcodeRefreshing = false; self.zcodeReadings = readings
                self.zcodeStatus = (source + " · ") + region.label + " · 已更新 · " + Date().formatted(date: .omitted, time: .shortened)
                var tracker = self.loadTracker()
                let announce = tracker.evaluate(readings, enabled: self.enabled && !self.quiet)
                self.saveTracker(tracker)
                for reading in announce { self.speak(QuotaAlertTracker.message(reading)) }
            } catch {
                guard let self, self.generation == revision, !Task.isCancelled else { return }
                self.zcodeRefreshing = false; self.zcodeReadings = []
                if usesClient {
                    self.zcodeStatus = "客户端额度不可用：请在 ZCode 登录并打开 Coding Plan 额度，或切换手动输入使用已保存密钥"
                } else if (error as? TextProcessingFailure) == .keychainTimedOut {
                    self.zcodeStatus = "钥匙串读取超时；请稍后重试"
                } else if (error as? TextProcessingFailure) == .keychainDenied {
                    self.zcodeStatus = "钥匙串未允许读取已保存密钥；请在系统提示中允许后重试"
                } else { self.zcodeStatus = "额度未知：请求失败，请检查区域、密钥和网络" }
            }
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

private final class QuotaNoRedirect: NSObject, URLSessionTaskDelegate, Sendable {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}
