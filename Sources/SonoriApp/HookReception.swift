import Foundation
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
                        prefs.setHookEnabled("zcode", true); prefs.setHookEnabled("deepseek-harness", true); prefs.setHookEnabled("claude-code", true)
                        state.sourcePreferences = prefs
                    }
                    state.sourcePreferences?.defaults = Dictionary(uniqueKeysWithValues: ["codex", "cursor", "opencode", "zcode", "deepseek-harness", "claude-code"].map { ($0, defaults) })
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
                guard let self else { return 503 }
                guard request.path == "/hook" else { return 202 }
                do {
                    guard let completion = try HookPayload.decode(request.body, agent: request.agent, home: self.sourceRoots.home) else {
                        self.hookStatus = "Hook 已收到生命周期事件；尚无最终正文"
                        self.writeHookPreview(directory, preview: preview, result: "lifecycle")
                        return 202
                    }
                    if completion.source == "zcode" {
                        guard (self.store.snapshot.sourcePreferences ?? SourcePreferences()).isEnabled(platform: "zcode") else { return 403 }
                        let key = completion.session + "\u{0}" + completion.nativeID
                        if self.pendingZCode[key] != nil { return 202 }
                        guard self.pendingZCode.count < 64 else { return 503 }
                        let database = self.sourceRoots.home.appendingPathComponent(".zcode/cli/db/db.sqlite")
                        self.pendingZCode[key] = Task { [weak self] in
                            defer { self?.pendingZCode.removeValue(forKey: key) }
                            // Hooks return immediately; continuation can take several minutes.
                            for _ in 0..<1200 {
                                guard !Task.isCancelled, let self,
                                      (self.store.snapshot.sourcePreferences ?? SourcePreferences()).isEnabled(platform: "zcode") else { return }
                                let final = await Task.detached(priority: .utility) {
                                    try? ZCodeCompletion.resolve(completion, database: database)
                                }.value
                                if let final {
                                    do {
                                        let outcome = try await HookIngest.receive(final, in: self.store, roots: self.sourceRoots, silent: preview && !summaryPreview)
                                        self.recordHookOutcome(outcome, directory: directory, preview: preview)
                                    } catch { self.hookStatus = "ZCode 最终回报未保存" }
                                    return
                                }
                                try? await Task.sleep(for: .milliseconds(500))
                            }
                            self?.hookStatus = "ZCode 未取得最终完成标记；本次未播报"
                        }
                        return 202
                    }
                    let outcome = try await HookIngest.receive(completion, in: self.store, roots: self.sourceRoots, silent: preview && !summaryPreview)
                    if case .received = outcome { self.notice = "已收到 Hook 回报，可在历史中查看。" }
                    self.recordHookOutcome(outcome, directory: directory, preview: preview)
                    switch outcome { case .received: return 201; case .duplicate: return 200; case .disabled: return 403 }
                } catch InboxFailure.conflict { return 409 }
                catch HookFailure.missingCompletion { return 422 }
                catch {
                    self.hookStatus = "Hook 回报未保存：载荷、身份或存储检查失败"
                    self.writeHookPreview(directory, preview: preview, result: "rejected:" + ((error as? HookFailure).map { String(describing: $0) } ?? String(describing: type(of: error))))
                    return 422
                }
            }, status: { [weak self] value in
                self?.hookStatus = value
                self?.writeHookPreview(directory, preview: preview, result: "listener")
            })
            hookListener?.start(port: port)
            AppDelegate.hooksToStop = hookListener
        } catch { hookStatus = "Hook 接收不可用：本机鉴权文件无效" }
    }
    private func recordHookOutcome(_ outcome: IntakeOutcome, directory: URL, preview: Bool) {
        switch outcome {
        case .received: hookStatus = "Hook 回报已保存"; writeHookPreview(directory, preview: preview, result: "received")
        case .duplicate: hookStatus = "Hook 重试已去重"; writeHookPreview(directory, preview: preview, result: "duplicate")
        case .disabled: hookStatus = "Hook 回报未保存：该平台已关闭"; writeHookPreview(directory, preview: preview, result: "disabled")
        }
    }
    private func writeHookPreview(_ directory: URL, preview: Bool, result: String) {
        guard preview else { return }
        let evidence: [String: Any] = ["processID": ProcessInfo.processInfo.processIdentifier, "status": hookStatus,
                                      "result": result, "reports": store.snapshot.reports.count, "queue": store.snapshot.queue.count,
                                      "sourceMonitoring": false, "automaticPlayback": store.snapshot.automatic]
        if let data = try? JSONSerialization.data(withJSONObject: evidence, options: [.sortedKeys]) {
            try? data.write(to: directory.appendingPathComponent("hook-preview-status.json"), options: .atomic)
        }
    }
}

/// The in-app installer for the Claude Code `Stop` hook. Isolated instances point `sourceRoots.home`
/// at their temporary fixture folder, so verification never edits the user's real settings.
@MainActor extension AppModel {
    private var claudeInstaller: ClaudeCodeHook.Installer { .init(home: sourceRoots.home) }
    func claudeHookInstalled() -> Bool { claudeInstaller.isInstalled() }
    /// Returns a user-facing result. Installing is an explicit opt-in, so it also turns reception on.
    func setClaudeHookInstalled(_ install: Bool) -> String {
        do {
            if install {
                guard let url = Bundle.module.url(forResource: "sonori-hook", withExtension: "sh", subdirectory: "Resources") else { return "安装失败：App 内缺少转发脚本" }
                try claudeInstaller.install(forwarder: Data(contentsOf: url))
                setPlatformEnabled(ClaudeCodeHook.source, true)
                return "已安装。新开的 Claude Code 会话每轮结束后会交给 Sonori 播报。"
            }
            try claudeInstaller.uninstall()
            return "已移除 Sonori 的 Claude Code Hook；其他设置未改动。"
        } catch ClaudeCodeHook.InstallFailure.unreadableSettings {
            return "未修改：~/.claude/settings.json 不是有效 JSON，请先修正"
        } catch ClaudeCodeHook.InstallFailure.symlink {
            return "未修改：settings.json 是符号链接，请手动添加"
        } catch {
            return "未修改：\(Self.failureMessage(error))"
        }
    }
}
