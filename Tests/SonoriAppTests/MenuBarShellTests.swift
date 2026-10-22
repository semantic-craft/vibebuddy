import XCTest
import AppKit
import AVFoundation
import SonoriCore
@testable import SonoriApp

@MainActor final class MenuBarShellTests: XCTestCase {
    func testMenuCountTracksPlaybackQueueNotReportsInMemory() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriMenuCountTests-\(UUID())")
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        try store.update { $0.paused = true }  // tests queue first and start with togglePause(); a fresh store listens since #236
        let model = AppModel(store: store, housekeeping: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()))
        let icon = MenuBarIcon(model: model, store: store, player: model.player)
        let profile = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "isolated", stableAgentID: "history"), name: "Stub", voice: VoiceProfile(voiceID: "stub", language: "zh-CN"))
        try store.save(profile)
        store.isPinned = { _ in true }
        try store.update { state in
            state.reports = (0..<20).map {
                Report(nativeID: "history-\($0)", agent: profile.id, text: "Unread history", occurredAt: .now)
            }
        }
        XCTAssertEqual(icon.pendingCount, 0, "Reports in memory must not inflate the menu count")
        for report in store.snapshot.reports.prefix(10) { try store.enqueue(report.id) }
        XCTAssertEqual(icon.pendingCount, 10)
        try store.removePending(except: nil)
        XCTAssertEqual(icon.pendingCount, 0)
    }

    func testMenuCountExcludesCurrentReport() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriActiveCountTests-\(UUID())")
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        try store.update { $0.paused = true }  // tests queue first and start with togglePause(); a fresh store listens since #236
        let services = VoiceServices(credentials: MemoryVoiceCredentials())
        let model = AppModel(store: store, housekeeping: false, voiceServices: services)
        let speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, services: services)
        defer { player.stopAll() }
        let icon = MenuBarIcon(model: model, store: store, player: player)
        var profile = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "isolated", stableAgentID: "active"), name: "Stub", voice: try XCTUnwrap(PlaybackController.defaultVoice))
        profile.reading = ReadingSettings()
        try store.save(profile)
        for index in 0..<2 {
            let report = Report(nativeID: "active-\(index)", agent: profile.id, text: "★ Full report", occurredAt: .now)
            try store.receive(report, historical: true)
            try store.enqueue(report.id)
        }
        XCTAssertEqual(icon.pendingCount, 2)
        player.togglePause()
        XCTAssertNotNil(player.current, store.snapshot.reports.compactMap(\.failure).joined(separator: "; "))
        XCTAssertEqual(store.snapshot.queue.count, 2)
        XCTAssertEqual(icon.pendingCount, 1, "The current report is not waiting for its turn")
        player.togglePause()
        XCTAssertEqual(icon.pendingCount, 1, "Pausing must preserve the distinction between current and waiting reports")
    }

    func testMenuGlyphGivesEachStateItsOwnTemplateShape() {
        let states: [MenuBarState] = [.quiet, .speaking, .doNotDisturb, .pending, .paused]
        let masks = states.map { state -> [UInt8] in
            let image = SuzuGlyph.image(for: state)
            XCTAssertTrue(image.isTemplate, "\(state) must follow the menu bar foreground")
            XCTAssertEqual(image.size, NSSize(width: 18, height: 18))
            let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 36, pixelsHigh: 36, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
            image.draw(in: NSRect(x: 0, y: 0, width: 36, height: 36))
            NSGraphicsContext.restoreGraphicsState()
            let alphas = (0..<36).flatMap { y in (0..<36).map { x in rep.colorAt(x: x, y: y)?.alphaComponent ?? 0 } }
            XCTAssertTrue(alphas.contains { $0 < 0.05 } && alphas.contains { $0 > 0.95 }, "\(state) needs a visible silhouette on transparency")
            return alphas.map { $0 > 0.5 ? 1 : 0 }
        }
        // Template images are one colour, so a state that only differed by colour would be invisible (#236).
        XCTAssertEqual(Set(masks).count, states.count, "every menu bar state must be told apart by shape")
    }

    func testPendingStatusPriority() {
        XCTAssertEqual(MenuBarState.resolve(isQuiet: false, isSpeaking: false, hasPending: true), .pending)
        XCTAssertEqual(MenuBarState.resolve(isQuiet: false, isSpeaking: true, hasPending: true), .speaking)
        XCTAssertEqual(MenuBarState.resolve(isQuiet: true, isSpeaking: true, hasPending: true), .doNotDisturb)
        // Paused with reports waiting is its own state (#236): its own bell shape, and the card says what to press.
        XCTAssertEqual(MenuBarState.resolve(isQuiet: false, isSpeaking: false, hasPending: true, isPaused: true), .paused)
        XCTAssertEqual(MenuBarState.resolve(isQuiet: false, isSpeaking: false, hasPending: false, isPaused: true), .quiet, "paused with nothing waiting holds nothing back")
        XCTAssertEqual(MenuBarState.paused.accessibilityText, "已暂停")
        XCTAssertEqual(status(isPaused: true, pending: 3).line, "已暂停，3 条待播；按「继续」播放")
        XCTAssertEqual(status(pending: 2, quiet: .manual).line, "勿扰中，回报先排队")
        XCTAssertEqual(status(quietUntilHour: 8).line, "勿扰到 08:00")
    }

    private func status(reading: Bool = false, phase: PlaybackPhase = .idle, failure: PlaybackFailure? = nil, isPaused: Bool = false, pending: Int = 0,
                        quiet: QuietMode = .off, quietUntilHour: Int? = nil, now: Date = Date(timeIntervalSince1970: 1_000)) -> PanelStatus {
        PanelStatus.resolve(reading: reading, phase: phase, failure: failure, isPaused: isPaused, pending: pending, quiet: quiet, quietUntilHour: quietUntilHour, now: now)
    }

    /// The headline, the card line and the spoken value come from one place (#305, #307, #308): paused
    /// with nothing queued says so, a failure names its reason and report, and nothing reads 「等待朗读」
    /// while the card says otherwise.
    func testPanelStatusSaysPausedFailedAndQuietConsistently() {
        let paused = status(isPaused: true)
        XCTAssertEqual(paused.headline, "已暂停")
        XCTAssertEqual(paused.line, "已暂停；新回报先排队，按「继续」播放")
        XCTAssertEqual(paused.accessibilityValue, paused.line)
        let quiet = status(quiet: .manual)
        XCTAssertEqual(quiet.headline, "勿扰"); XCTAssertEqual(quiet.accessibilityValue, "勿扰中，回报先排队")
        let now = Date(timeIntervalSince1970: 1_000)
        let timed = status(quiet: .timed(until: now.addingTimeInterval(14 * 60 + 58)), now: now)
        XCTAssertEqual(timed.headline, "静音中"); XCTAssertEqual(timed.line, "静音中，约 15 分钟后恢复；回报先排队")
        XCTAssertEqual(status(pending: 2).headline, "等待播放"); XCTAssertEqual(status(pending: 2).line, "2 条等待播放")
        XCTAssertEqual(status().line, "安静，等下一条回报")
        let failed = status(phase: .failed(provider: "system", reason: .other), failure: PlaybackFailure(reportID: "r1", message: "指定系统声音不可用"))
        XCTAssertEqual(failed.headline, "播放失败"); XCTAssertEqual(failed.line, "指定系统声音不可用")
        XCTAssertEqual(failed.retryReportID, "r1"); XCTAssertEqual(failed.accessibilityValue, "指定系统声音不可用")
        XCTAssertEqual(status(phase: .failed(provider: "minimax", reason: .quota)).line, "MiniMax 生成失败 · 额度不足", "without a record the phase's reason still shows")
        XCTAssertNil(status(phase: .failed(provider: "minimax", reason: .quota)).retryReportID)
        XCTAssertEqual(status(reading: true, phase: .playing(voice: "Ara")).accessibilityValue, "播放中 · Ara")
        XCTAssertNil(status(reading: true, phase: .playing(voice: "Ara")).line)
    }

    /// The lineup shows the speaker the menu asked for (#309): a platform filter that hides it
    /// gives way to 全部, one that already shows it stays, and the lifecycle segment follows the speaker.
    func testLineupFiltersShowTheRequestedSpeaker() {
        let codex = AgentIdentity.projectSpeaker("codex", project: "p1")
        XCTAssertEqual(LineupWall.filters(showing: codex, selection: .platform("claude-code"), showEnded: false, active: true).selection, .all)
        XCTAssertEqual(LineupWall.filters(showing: codex, selection: .platform("codex"), showEnded: false, active: true).selection, .platform("codex"))
        XCTAssertEqual(LineupWall.filters(showing: codex, selection: .group("团队"), showEnded: false, active: true).selection, .all)
        XCTAssertTrue(LineupWall.filters(showing: codex, selection: .all, showEnded: false, active: false).showEnded)
        XCTAssertFalse(LineupWall.filters(showing: codex, selection: .all, showEnded: true, active: true).showEnded)
    }

    func testThreeStatesAndQuietPrecedence() {
        XCTAssertEqual(MenuBarState.resolve(isQuiet: false, isSpeaking: false), .quiet)
        XCTAssertEqual(MenuBarState.resolve(isQuiet: false, isSpeaking: true), .speaking)
        XCTAssertEqual(MenuBarState.resolve(isQuiet: true, isSpeaking: false), .doNotDisturb)
        XCTAssertEqual(MenuBarState.resolve(isQuiet: true, isSpeaking: true), .doNotDisturb)
        XCTAssertFalse(AppDelegate().applicationShouldTerminateAfterLastWindowClosed(NSApplication.shared))
    }

    func testCapsuleDoesNotBecomeKeyAndRetriggerRestartsFourSeconds() async throws {
        _ = NSApplication.shared
        let capsule = CapsuleController()
        let keyWindow = NSWindow(contentRect: NSRect(x: 100, y: 100, width: 300, height: 200), styleMask: [.titled], backing: .buffered, defer: false)
        keyWindow.isReleasedWhenClosed = false
        keyWindow.makeKeyAndOrderFront(nil)
        let previousKey = NSApp.keyWindow
        let previousFront = NSWorkspace.shared.frontmostApplication?.processIdentifier
        capsule.show(name: "Stub", text: "隔离测试回报")
        XCTAssertTrue(capsule.panel.isVisible)
        XCTAssertFalse(capsule.panel.canBecomeKey)
        XCTAssertFalse(capsule.panel.canBecomeMain)
        XCTAssertFalse(capsule.panel.ignoresMouseEvents)
        XCTAssertFalse(capsule.panel.collectionBehavior.contains(.canJoinAllSpaces))
        XCTAssertFalse(capsule.panel.collectionBehavior.contains(.fullScreenAuxiliary))
        XCTAssertTrue(capsule.panel.styleMask.contains(.nonactivatingPanel))
        XCTAssertEqual(NSApp.keyWindow, previousKey)
        XCTAssertEqual(NSWorkspace.shared.frontmostApplication?.processIdentifier, previousFront)
        try await Task.sleep(for: .seconds(2))
        capsule.show(name: "Stub", text: "第二条回报")
        try await Task.sleep(for: .milliseconds(2300))
        XCTAssertTrue(capsule.panel.isVisible, "旧定时器不能收起新回报")
        try await Task.sleep(for: .seconds(2))
        XCTAssertFalse(capsule.panel.isVisible)
        keyWindow.close()
    }

    func testClosingShellWindowsRestoresAccessory() {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.regular)
        let first = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 200, height: 200), styleMask: [.titled, .closable], backing: .buffered, defer: false)
        let second = NSWindow(contentRect: NSRect(x: 220, y: 0, width: 200, height: 200), styleMask: [.titled, .closable], backing: .buffered, defer: false)
        first.isReleasedWhenClosed = false; second.isReleasedWhenClosed = false
        first.contentView = ShellWindowObserver(); second.contentView = ShellWindowObserver()
        first.orderFrontRegardless(); second.orderFrontRegardless()
        first.close()
        XCTAssertEqual(NSApp.activationPolicy(), .regular)
        second.close()
        XCTAssertEqual(NSApp.activationPolicy(), .accessory)
        // SwiftUI can reuse a closed Window's NSWindow and content view.
        first.makeKeyAndOrderFront(nil)
        NotificationCenter.default.post(name: NSWindow.didBecomeMainNotification, object: first)
        second.makeKeyAndOrderFront(nil)
        NotificationCenter.default.post(name: NSWindow.didBecomeMainNotification, object: second)
        XCTAssertEqual(NSApp.activationPolicy(), .regular)
        first.close()
        XCTAssertEqual(NSApp.activationPolicy(), .regular)
        second.close()
        XCTAssertEqual(NSApp.activationPolicy(), .accessory)
    }

    func testReopenedNonMainWindowKeepsDockWhileOtherWindowCloses() {
        _ = NSApplication.shared
        let first = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 200, height: 200), styleMask: [.titled, .closable], backing: .buffered, defer: false)
        let second = NSWindow(contentRect: NSRect(x: 220, y: 0, width: 200, height: 200), styleMask: [.titled, .closable], backing: .buffered, defer: false)
        first.isReleasedWhenClosed = false; second.isReleasedWhenClosed = false
        first.contentView = ShellWindowObserver(); second.contentView = ShellWindowObserver()
        first.close(); second.close()
        NSApp.setActivationPolicy(.regular)
        first.orderFrontRegardless(); second.orderFrontRegardless()
        // Opening an inactive app's window need not emit didBecomeMain.
        first.close()
        XCTAssertTrue(second.isVisible)
        XCTAssertEqual(NSApp.activationPolicy(), .regular)
        second.close()
        XCTAssertEqual(NSApp.activationPolicy(), .accessory)
    }

    func testPreviewWaveformResetsOnPauseAndStop() async throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriIconTests-\(UUID())")
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        let speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, processText: { _, _, _, _ in
            XCTFail("状态测试不能调用文本服务"); throw TextProcessingFailure.configuration
        })
        let voice = try XCTUnwrap(PlaybackController.defaultVoice)
        let profile = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "isolated", stableAgentID: "a"), name: "Stub", voice: voice)
        XCTAssertFalse(player.isSpeaking)
        player.preview(profile)
        XCTAssertFalse(player.isSpeaking, "提交语音不能当作已经开始")
        let utterance = try XCTUnwrap(speech.submitted.first)
        speech.emitStart(utterance)
        await Task.yield()
        XCTAssertTrue(player.isSpeaking)
        XCTAssertEqual(MenuBarState.resolve(isQuiet: false, isSpeaking: player.isSpeaking), .speaking)
        player.togglePause() // Pause the active preview even when the report queue starts paused.
        XCTAssertFalse(player.isSpeaking)
        player.togglePause()
        speech.emitContinue(utterance)
        await Task.yield()
        XCTAssertTrue(player.isSpeaking)
        player.skip()
        speech.emitStart(utterance) // Late callbacks must not resurrect a stopped preview.
        await Task.yield()
        XCTAssertFalse(player.isSpeaking)
    }

    func testDoNotDisturbDuringPreparationDefersSpeechUntilReleased() async throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriDNDTests-\(UUID())")
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        try store.update { $0.paused = true }  // tests queue first and start with togglePause(); a fresh store listens since #236
        var profile = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "isolated", stableAgentID: "a"), name: "Stub", voice: try XCTUnwrap(PlaybackController.defaultVoice))
        var reading = ReadingSettings(); reading.summary = true; profile.reading = reading
        try store.save(profile)
        try store.update { $0.textService = TextServiceSettings() }
        let report = Report(nativeID: "stub-summary", agent: profile.id, text: "★ Stub report", occurredAt: .now)
        try store.receive(report, historical: false)
        let speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, processText: { _, reading, _, _ in
            try await Task.sleep(for: .milliseconds(100))
            return ProcessedText(text: "Stub prepared", settings: reading, model: "stub")
        })
        defer { player.stopAll() }
        var announcements = 0
        player.onReportPlayback = { _ in announcements += 1 }
        player.togglePause()
        XCTAssertNotNil(player.current)
        player.doNotDisturb = true
        try await Task.sleep(for: .milliseconds(250))
        XCTAssertNotNil(store.snapshot.queue.first?.preparedText)
        XCTAssertFalse(player.isSpeaking, "准备期间开启勿扰，完成后也不能开始播报")
        XCTAssertEqual(announcements, 0)
        XCTAssertEqual(store.snapshot.reports.first?.playback, .queued)
        XCTAssertTrue(speech.submitted.isEmpty)
        player.doNotDisturb = false
        XCTAssertEqual(speech.submitted.count, 1, "解除勿扰后提交已准备好的任务")
        XCTAssertFalse(player.isSpeaking)
        speech.emitStart(try XCTUnwrap(speech.submitted.first))
        await Task.yield()
        XCTAssertTrue(player.isSpeaking)
        XCTAssertEqual(announcements, 1)
        player.togglePause()
        speech.emitContinue(try XCTUnwrap(speech.submitted.first))
        await Task.yield()
        XCTAssertFalse(player.isSpeaking, "晚到的恢复回调不能覆盖用户刚设置的暂停")
        player.togglePause()
        speech.emitContinue(try XCTUnwrap(speech.submitted.first))
        await Task.yield()
        XCTAssertTrue(player.isSpeaking)
        XCTAssertEqual(announcements, 1, "恢复同一任务不能重复弹出胶囊")
    }

    func testScheduledQuietHoursPreserveExplicitHistoryReplay() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriHistoryTests-\(UUID())")
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        try store.update { $0.paused = true }  // tests queue first and start with togglePause(); a fresh store listens since #236
        let profile = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "isolated", stableAgentID: "a"), name: "Stub", voice: try XCTUnwrap(PlaybackController.defaultVoice))
        try store.save(profile)
        let report = Report(nativeID: "history", agent: profile.id, text: "Preserved original", occurredAt: .now)
        try store.receive(report, historical: true)
        let hour = Calendar.current.component(.hour, from: Date())
        try store.update { $0.quietHoursEnabled = true; $0.quietStart = hour; $0.quietEnd = (hour + 1) % 24 }
        XCTAssertTrue(store.snapshot.isQuiet(at: .now))
        try store.enqueue(report.id)
        let speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, processText: { _, _, _, _ in
            XCTFail("原文重播不能调用文本服务"); throw TextProcessingFailure.configuration
        })
        defer { player.stopAll() }
        player.togglePause()
        XCTAssertEqual(speech.submitted.count, 1)
        XCTAssertEqual(store.snapshot.reports.first?.text, "Preserved original")
    }

    func testManualDoNotDisturbHidesCapsuleAndBlocksPump() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriShellTests-\(UUID())")
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        let model = AppModel(store: store, housekeeping: false)
        model.capsule.show(name: "Stub", text: "勿扰测试")
        model.manualDoNotDisturb = true
        XCTAssertFalse(model.capsule.panel.isVisible)
        XCTAssertTrue(model.player.doNotDisturb)
        let agent = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "isolated", stableAgentID: "a"), name: "Stub", voice: VoiceProfile(voiceID: "missing-stub-voice", language: "zh-CN"))
        try store.save(agent)
        let report = Report(nativeID: "stub-report", agent: agent.id, text: "★ Stub report", occurredAt: .now)
        try store.receive(report, historical: false)
        try store.update { $0.paused = false }
        model.player.pump()
        XCTAssertEqual(store.snapshot.queue.count, 1)
        XCTAssertEqual(store.snapshot.reports.first?.playback, .queued)
        model.manualDoNotDisturb = false
        XCTAssertFalse(model.player.doNotDisturb)
        XCTAssertEqual(store.snapshot.reports.first?.playback, .failed, "结束勿扰后队列恢复并明确报告 stub 声音缺失")
    }

    /// The empty panel read 「安装平台 Hook」 whenever no report was in memory, which is every
    /// launch since reports are not kept, so a Mac with its hooks installed was asked to install again.
    func testEmptyPanelNamesConnectedPlatformsInsteadOfAskingToInstall() throws {
        let info = Platform.display
        let fresh = MenuEmptyState.resolve([(info("claude-code"), .awaitingOptIn), (info("codex"), .unlinked), (info("deepseek-harness"), .awaitingOptIn)])
        XCTAssertEqual(fresh.title, "等待第一条回报")
        XCTAssertEqual(fresh.action, "设置平台…")
        XCTAssertTrue(fresh.detail.contains("安装"), "nothing connected yet is the one case that asks for the install step")
        let linked = MenuEmptyState.resolve([(info("claude-code"), .hookInstalled), (info("codex"), .unlinked), (info("grok-build"), .awaitingOptIn), (info("herdr"), .turnedOff)])
        XCTAssertEqual(linked.title, "已接入 Claude Code")
        XCTAssertEqual(linked.action, "查看平台…")
        XCTAssertFalse(linked.detail.contains("安装"), "a hook in place is never asked for again, whatever the other platforms")
        XCTAssertEqual(MenuEmptyState.resolve([(info("deepseek-harness"), .external), (info("grok-bot"), .watching)]).title, "已接入 DeepSeek Harness、Grok Bot",
                       "read-only listeners and watched caches are connected without a hook")
        XCTAssertEqual(MenuEmptyState.resolve([(info("claude-code"), .hookInstalled), (info("codex"), .hookInstalled), (info("deepseek-harness"), .external), (info("antigravity"), .hookInstalled)]).title,
                       "已接入 Claude Code、Codex 等 4 个平台")

        // Through the real install path: the hook written to this fixture home is what the panel reads at the next launch.
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriMenuEmpty-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let model = AppModel(store: store, housekeeping: false, sourceRoots: SourceRoots(home: root.appendingPathComponent("home")))
        XCTAssertEqual(MenuEmptyState.resolve(model: model, store: store).action, "设置平台…")
        XCTAssertTrue(model.setHookInstalled(ClaudeCodeHook.source, true).hasPrefix("已安装"))
        XCTAssertEqual(MenuEmptyState.resolve(model: model, store: store).title, "已接入 Claude Code")
        XCTAssertTrue(store.snapshot.reports.isEmpty, "the panel is still in its empty state; only the copy changed")
    }

    /// Recent list keyboard: a report arriving at the top while one is highlighted must not
    /// move Return onto a different report; a highlight that drops out of the list clears.
    func testRecentHighlightFollowsTheReportNotItsRow() {
        var cursor = RecentCursor()
        cursor.move(up: false, in: ["b", "a"])
        XCTAssertEqual(cursor.resolved(in: ["b", "a"]), "b", "first press lands on the newest report")
        cursor.move(up: false, in: ["b", "a"])
        cursor.move(up: false, in: ["b", "a"])
        XCTAssertEqual(cursor.resolved(in: ["b", "a"]), "a", "stops at the bottom")
        XCTAssertEqual(cursor.resolved(in: ["c", "b", "a"]), "a", "a new arrival keeps the highlighted report")
        cursor.move(up: true, in: ["c", "b", "a"])
        XCTAssertEqual(cursor.resolved(in: ["c", "b", "a"]), "b")
        XCTAssertNil(cursor.resolved(in: ["e", "d", "c"]), "a report that left the recent list is not replayed")
    }
}
