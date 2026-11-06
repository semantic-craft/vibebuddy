import AppKit
import OSLog
import SonoriCore

private let hookLog = Logger(subsystem: "Sonori", category: "Hook")

/// A refused payload's top-level field names (its schema, never its values), for the log: the
/// one trace of a changed payload shape that stays on the user's Mac.
private func fieldNames(_ body: Data) -> String {
    guard let object = try? JSONSerialization.jsonObject(with: body) as? [String: Any] else { return "(not an object)" }
    return object.keys.sorted().prefix(32).map { String($0.prefix(64)) }.joined(separator: ",")
}

@MainActor extension AppModel {
    func startHooks(directory: URL, preview: Bool, port: UInt16, tokenFile: URL?) {
        dshReceptionAllowed = !preview
        updateDSHReception()
        do {
            let summaryPreview = preview && (ProcessInfo.processInfo.arguments.contains("--hook-summary-preview") || HookPipelineFixture.enabled)
            if summaryPreview {
                // Only the isolated store: normal automatic queue/preparation, no fake summary.
                // Every job requests translation and fails at the empty in-memory key store,
                // before network/audio; never fall back to speaking the original text.
                var reading = ReadingSettings(); reading.summary = true; reading.language = .ja
                var service = TextServiceSettings(); service.endpoint = "https://example.invalid/"; service.model = "credential-free-probe"
                var defaults = PlatformDefaults(); defaults.reading = reading
                defaults.voice = VoiceProfile(voiceID: "Aoede", language: "ja-JP", provider: "gemini")
                var rule = MilestoneRule(); rule.announcement = .all; defaults.milestoneRule = rule
                try store.update { state in
                    state.automatic = true; state.paused = false; state.textService = service
                    state.sourcePreferences = SourcePreferences()
                    if HookPipelineFixture.enabled {
                        var prefs = state.sourcePreferences ?? SourcePreferences()
                        for platform in Platform.all where platform.requiresOptIn { platform.setEnabled(true, in: &prefs) }
                        state.sourcePreferences = prefs
                    }
                    state.sourcePreferences?.defaults = Dictionary(uniqueKeysWithValues: Platform.all.map { ($0.id, defaults) })
                }
            }
            var tokens: [String]
            if preview {
                guard let tokenFile, tokenFile.standardizedFileURL.path.hasPrefix(directory.standardizedFileURL.path + "/") else { throw HookFailure.invalid }
                tokens = [try HookToken.read(tokenFile)]
            } else {
                tokens = [try HookToken.loadOrCreate(in: directory)]
                // Compatibility is deliberately limited to the local hook transport token.
                // No VibeBuddy keychain, provider credentials, preferences or inbox is read.
                let legacy = sourceRoots.home.appendingPathComponent("Library/Application Support/vibebuddy/token")
                if FileManager.default.fileExists(atPath: legacy.path) { tokens.append(try HookToken.read(legacy)) }
            }
            hookListener = HookListener(tokens: tokens, handler: { [weak self] request in
                await self?.handleHook(request, directory: directory, preview: preview, summaryPreview: summaryPreview) ?? 503
            }, status: { [weak self] value in
                self?.hookStatus = value
                self?.writeHookPreview(directory, preview: preview, result: "listener")
            })
            hookListener?.start(port: port)
            AppDelegate.hooksToStop = hookListener
            if !preview { upgradeInstalledHooks() }
            refreshInstalledHooks()
            if preview {
                // Reports live in memory only, so the acceptance scripts read them from the status
                // file; keep it current as playback and summaries change.
                hookPreviewObserver = store.$snapshot.dropFirst().sink { [weak self] _ in
                    Task { @MainActor [weak self] in self?.writeHookPreview(directory, preview: true, result: nil) }
                }
                // What each announcement opened with, so the acceptance can check prefixes and introductions.
                let previous = player.onReportPlayback
                player.onReportPlayback = { [weak self] job in
                    previous?(job)
                    var item: [String: Any] = ["reportID": job.reportID, "name": job.name]
                    if let prefix = job.prefix { item["prefix"] = prefix }
                    if let introduction = job.introduction { item["introduction"] = introduction }
                    self?.hookPreviewSpoken.append(item)
                    self?.writeHookPreview(directory, preview: true, result: nil)
                }
            }
        } catch { hookStatus = "Hook 接收不可用：本机鉴权文件无效" }
    }
    /// The HTTP status a hook client gets: 201 saved, 200 retry already saved, 202 lifecycle event
    /// without a final message or a turn start while 「任务开始时也播报」 is off, 403 platform off,
    /// 409 conflicting evidence, 422 rejected.
    func handleHook(_ request: HookHTTP.Request, directory: URL, preview: Bool, summaryPreview: Bool) async -> Int {
        guard request.path == "/hook" else { return 202 }
        // DSH now has one owner: the read-only file observer. Old installed
        // plugins may keep sending, but cannot duplicate or bypass its baseline.
        let agent = String(request.agent.prefix(64)), event = request.event.isEmpty ? "-" : String(request.event.prefix(64))
        if request.agent == "deepseek-harness", !preview { hookLog.notice("\(agent, privacy: .public) \(event, privacy: .public) retired"); return 410 }
        do {
            guard let completion = try HookPayload.decode(request.body, agent: request.agent, event: request.event, home: sourceRoots.home) else {
                hookStatus = "Hook 已收到生命周期事件；尚无最终正文"
                hookLog.notice("\(agent, privacy: .public) \(event, privacy: .public) lifecycle")
                writeHookPreview(directory, preview: preview, result: "lifecycle")
                return 202
            }
            let outcome = try await HookIngest.receive(completion, in: store, roots: sourceRoots, silent: preview && !summaryPreview)
            if case .received = outcome { notice = "已收到 Hook 回报。" }
            let key = Report.logKey(source: completion.source, session: completion.session, nativeID: completion.nativeID)
            hookLog.notice("\(completion.source, privacy: .public) \(completion.phase.rawValue, privacy: .public) \(outcome.logName, privacy: .public) report \(key, privacy: .public)")
            recordHookOutcome(outcome, directory: directory, preview: preview)
            switch outcome { case .received: return 201; case .duplicate: return 200; case .disabled: return 403; case .ignored: return 202 }
        } catch InboxFailure.conflict {
            hookLog.notice("\(agent, privacy: .public) \(event, privacy: .public) conflict")
            return 409
        } catch HookFailure.missingCompletion {
            hookLog.notice("\(agent, privacy: .public) \(event, privacy: .public) missingCompletion")
            return 422
        } catch {
            let refusal = error as? AntigravityHook.Rejection
            let reason = refusal?.rawValue ?? (error as? HookFailure).map { String(describing: $0) } ?? String(describing: type(of: error))
            hookStatus = refusal.map { "Antigravity 回报未保存：" + $0.explanation } ?? "Hook 回报未保存：载荷、身份或存储检查失败"
            hookLog.error("Rejected \(agent, privacy: .public) \(event, privacy: .public): \(reason, privacy: .public); fields \(fieldNames(request.body), privacy: .public)")
            writeHookPreview(directory, preview: preview, result: "rejected:" + reason)
            return 422
        }
    }
    private func recordHookOutcome(_ outcome: IntakeOutcome, directory: URL, preview: Bool) {
        switch outcome {
        case .received: hookStatus = "Hook 回报已保存"; writeHookPreview(directory, preview: preview, result: "received")
        case .duplicate: hookStatus = "Hook 重试已去重"; writeHookPreview(directory, preview: preview, result: "duplicate")
        case .disabled: hookStatus = "Hook 回报未保存：该平台已关闭"; writeHookPreview(directory, preview: preview, result: "disabled")
        case .ignored: hookStatus = "Hook 事件已收到；该时机的播报已在「播报」页关闭，未入队"; writeHookPreview(directory, preview: preview, result: "ignored")
        }
    }
    /// `result` nil keeps the last hook outcome (a snapshot change, not a new hook).
    func writeHookPreview(_ directory: URL, preview: Bool, result: String?) {
        guard preview else { return }
        if let result { lastHookPreviewResult = result }
        let reports: [[String: Any]] = store.snapshot.reports.map { report in
            var item: [String: Any] = ["id": report.id, "nativeID": report.nativeID, "source": report.agent.source, "text": report.text, "playback": report.playback.rawValue,
                                       "phase": (report.phase ?? .finished).rawValue]
            if let summary = report.summary { item["summary"] = summary }
            if let failure = report.failure { item["failure"] = failure }
            if let context = report.requirementContext { item["requirementContext"] = context }
            return item
        }
        let evidence: [String: Any] = ["processID": ProcessInfo.processInfo.processIdentifier, "status": hookStatus,
                                      "result": lastHookPreviewResult, "reports": store.snapshot.reports.count, "queue": store.snapshot.queue.count,
                                      "reportList": reports, "queueList": store.snapshot.queue.map(\.reportID), "spokenList": hookPreviewSpoken,
                                      "sourceMonitoring": false, "automaticPlayback": store.snapshot.automatic]
        if let data = try? JSONSerialization.data(withJSONObject: evidence, options: [.sortedKeys]) {
            try? data.write(to: directory.appendingPathComponent("hook-preview-status.json"), options: .atomic)
        }
    }
}

/// The in-app installers for the Claude Code and Codex hooks (`UserPromptSubmit` and `Stop`). Isolated
/// instances point `sourceRoots.home` at their temporary fixture folder, so verification never edits the user's files.
@MainActor extension AppModel {
    func hookInstalled(_ platform: String) -> Bool {
        (try? HookInstaller(home: sourceRoots.home, platform: platform, grokHome: sourceRoots.grokHome))?.isInstalled() ?? false
    }
    /// An installation from before the start line has only `Stop`; the user opted in to Sonori's
    /// hook already, so it is completed at launch rather than asking again.
    func upgradeInstalledHooks() {
        guard let url = Bundle.module.url(forResource: "sonori-hook", withExtension: "sh", subdirectory: "Resources"), let forwarder = try? Data(contentsOf: url) else { return }
        for platform in Platform.all {
            guard let installer = try? HookInstaller(home: sourceRoots.home, platform: platform.id, grokHome: sourceRoots.grokHome), installer.needsUpgrade() else { continue }
            if (try? installer.install(forwarder: forwarder)) == nil { hookStatus = "Hook 未升级：\(Platform.name(of: platform.id)) 的 hook 文件无法修改，请在设置里重新安装" }
        }
    }
    /// Returns a user-facing result. Installing is an explicit opt-in, so it also turns reception on.
    func setHookInstalled(_ platform: String, _ install: Bool) -> String {
        defer { refreshInstalledHooks() }
        let name = Platform.name(of: platform)
        do {
            let installer = try HookInstaller(home: sourceRoots.home, platform: platform, grokHome: sourceRoots.grokHome)
            if install {
                guard let url = Bundle.module.url(forResource: "sonori-hook", withExtension: "sh", subdirectory: "Resources") else { return "安装失败：App 内缺少转发脚本" }
                try installer.install(forwarder: Data(contentsOf: url))
                setPlatformEnabled(platform, true)
                return "已安装。新开的 \(name) 会话每轮开始和结束都会交给 Sonori 播报。"
            }
            try installer.uninstall()
            return "已移除 Sonori 的 \(name) Hook；其他设置未改动。"
        } catch HookInstallFailure.unreadableSettings {
            return "未修改：\(HookInstaller.hookFile(for: platform) ?? "hook 文件") 不是有效 JSON，请先修正"
        } catch HookInstallFailure.symlink {
            return "未修改：hook 文件是符号链接，请手动添加"
        } catch HookInstallFailure.unsupportedPlatform {
            return "\(name) 的接入由其自己的插件完成，Sonori 不写它的配置"
        } catch HookInstallFailure.switchedOff {
            return "未修改：ZCode 配置里 hooks.enabled 已显式关闭。要播报请在 ZCode 里重新打开它，再点安装。"
        } catch {
            return "未修改：\(Self.failureMessage(error))"
        }
    }
    /// The row and detail buttons: the result goes to the shared notice, which the panel, the lineup
    /// footer and both platform pages show (#310, #312).
    func installHook(_ platform: String) { notice = setHookInstalled(platform, true) }
    /// Removal is confirmed first, like the other destructive actions (#312). The confirmation is a
    /// parameter so the rule is tested without an alert; the views use the native one.
    func removeHook(_ platform: String, confirm: (DestructiveConfirmation) -> Bool = { $0.confirm() }) {
        guard confirm(.removeHook(platform: Platform.name(of: platform))) else { return }
        notice = setHookInstalled(platform, false)
    }
}
