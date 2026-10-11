import XCTest
import AppKit
import SonoriCore
@testable import SonoriApp

@MainActor final class MenuBarShellTests: XCTestCase {
    func testThreeStatesAndQuietPrecedence() {
        XCTAssertEqual(MenuBarState.resolve(isQuiet: false, isSpeaking: false).symbol, "speaker.wave.2")
        XCTAssertEqual(MenuBarState.resolve(isQuiet: false, isSpeaking: true).symbol, "waveform")
        XCTAssertEqual(MenuBarState.resolve(isQuiet: true, isSpeaking: false).symbol, "moon.fill")
        XCTAssertEqual(MenuBarState.resolve(isQuiet: true, isSpeaking: true).symbol, "moon.fill")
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
        let first = NSWindow(contentRect: .zero, styleMask: [.titled, .closable], backing: .buffered, defer: false)
        let second = NSWindow(contentRect: .zero, styleMask: [.titled, .closable], backing: .buffered, defer: false)
        first.isReleasedWhenClosed = false; second.isReleasedWhenClosed = false
        first.contentView = ShellWindowObserver(); second.contentView = ShellWindowObserver()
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

    func testPreviewWaveformResetsOnPauseAndStop() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriIconTests-\(UUID())")
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        let player = PlaybackController(store: store, processText: { _, _, _ in
            XCTFail("状态测试不能调用文本服务"); throw TextProcessingFailure.configuration
        })
        let voice = try XCTUnwrap(PlaybackController.defaultVoice)
        let profile = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "isolated", stableAgentID: "a"), name: "Stub", voice: voice)
        XCTAssertFalse(player.isSpeaking)
        player.preview(profile)
        XCTAssertTrue(player.isSpeaking)
        XCTAssertEqual(MenuBarState.resolve(isQuiet: false, isSpeaking: player.isSpeaking).symbol, "waveform")
        player.togglePause() // Store starts paused; resume, then pause.
        player.togglePause()
        XCTAssertFalse(player.isSpeaking)
        player.skip()
        XCTAssertFalse(player.isSpeaking)
    }

    func testManualDoNotDisturbHidesCapsuleAndBlocksPump() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriShellTests-\(UUID())")
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        let model = AppModel(store: store, startMonitoring: false)
        model.capsule.show(name: "Stub", text: "勿扰测试")
        model.manualDoNotDisturb = true
        XCTAssertFalse(model.capsule.panel.isVisible)
        XCTAssertTrue(model.player.doNotDisturb)
        let agent = AgentProfile(id: AgentIdentity(source: "stub", accountScope: "isolated", stableAgentID: "a"), name: "Stub", voice: VoiceProfile(voiceID: "missing-stub-voice", language: "zh-CN"))
        try store.save(agent)
        let report = Report(nativeID: "stub-report", agent: agent.id, text: "Stub report", occurredAt: .now)
        try store.receive(report, historical: false)
        try store.update { $0.paused = false }
        model.player.pump()
        XCTAssertEqual(store.snapshot.queue.count, 1)
        XCTAssertEqual(store.snapshot.reports.first?.playback, .queued)
        model.manualDoNotDisturb = false
        XCTAssertFalse(model.player.doNotDisturb)
        XCTAssertEqual(store.snapshot.reports.first?.playback, .failed, "结束勿扰后队列恢复并明确报告 stub 声音缺失")
    }
}
