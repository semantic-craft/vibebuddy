import AppKit
import SonoriCore

@MainActor extension AppModel {
    func startHooks(directory: URL, preview: Bool, port: UInt16, tokenFile: URL?) {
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
        do {
            guard let completion = try HookPayload.decode(request.body, agent: request.agent, event: request.event, home: sourceRoots.home) else {
                hookStatus = "Hook 已收到生命周期事件；尚无最终正文"
                writeHookPreview(directory, preview: preview, result: "lifecycle")
                return 202
            }
            let outcome = try await HookIngest.receive(completion, in: store, roots: sourceRoots, silent: preview && !summaryPreview)
            if case .received = outcome { notice = "已收到 Hook 回报。" }
            recordHookOutcome(outcome, directory: directory, preview: preview)
            switch outcome { case .received: return 201; case .duplicate: return 200; case .disabled: return 403; case .ignored: return 202 }
        } catch InboxFailure.conflict { return 409 }
        catch HookFailure.missingCompletion { return 422 }
        catch {
            hookStatus = "Hook 回报未保存：载荷、身份或存储检查失败"
            writeHookPreview(directory, preview: preview, result: "rejected:" + ((error as? HookFailure).map { String(describing: $0) } ?? String(describing: type(of: error))))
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
        } catch {
            return "未修改：\(Self.failureMessage(error))"
        }
    }

    /// DeepSeek Harness: run the user's own `dsh` to add or remove the bundled plugin in the desktop profile.
    func setDSHPluginInstalled(_ install: Bool) async -> String {
        guard NSRunningApplication.runningApplications(withBundleIdentifier: DSHPluginInstaller.bundleID).isEmpty else {
            return "未修改：请先完全退出 DeepSeek Harness（⌘Q），再点一次"
        }
        let installer = DSHPluginInstaller(home: sourceRoots.home)
        do {
            if install {
                guard let url = Bundle.module.url(forResource: DSHPluginInstaller.package, withExtension: nil, subdirectory: "Resources") else { return "安装失败：App 内缺少插件包" }
                try await installer.install(from: url)
                setPlatformEnabled("deepseek-harness", true)
                return "已安装。重新打开 DeepSeek Harness 后，每个完成的回合都会交给 Sonori 播报。"
            }
            try await installer.uninstall()
            return "已移除 Sonori 插件；重新打开 DeepSeek Harness 后生效。"
        } catch DSHPluginInstaller.Failure.dshMissing {
            return "未找到 dsh：请先安装 DeepSeek Harness 桌面版"
        } catch DSHPluginInstaller.Failure.profileMissing {
            return "未修改：请先打开一次 DeepSeek Harness 桌面版，再完全退出后重试"
        } catch DSHPluginInstaller.Failure.failed(let line) {
            return "dsh 执行失败：\(line)"
        } catch {
            return "未修改：\(Self.failureMessage(error))"
        }
    }
}
