import XCTest
import SwiftUI
import AppKit
import ApplicationServices
import Combine
import SonoriCore
@testable import SonoriApp

/// 阵容墙与声音侧栏的反馈（#318–#322）：行状态词汇、平台行措辞、来源角标、试听态、页脚提示。
@MainActor final class LineupFeedbackTests: XCTestCase {
    private var root: URL!
    private var store: InboxStore!
    private var model: AppModel!
    private var windows: [NSWindow] = []
    private let codex = AgentIdentity.platformSpeaker("codex")
    private let project = AgentIdentity.projectSpeaker("codex", project: "path:/fixture/sonori")

    override func setUpWithError() throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriLineupFeedback-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        try store.save(AgentProfile(id: codex, name: "Codex", voice: store.defaultVoice))
        // Project speakers are created following their platform; a legacy nil would read as overriding.
        var member = AgentProfile(id: project, name: "sonori", voice: store.defaultVoice); member.overridesDefaults = false
        try store.save(member)
        model = AppModel(store: store, housekeeping: false)
    }
    override func tearDown() {
        windows.forEach { $0.close() }; windows = []
        if let root { try? FileManager.default.removeItem(at: root) }
    }

    // MARK: #318 行状态：手动朗读和项目静音是两种状态，不共用「已静音」。
    func testManualReadingIsNotWordedAsMuted() {
        let manual = SpeakerStanding(automatic: false, muted: false, reading: nil)
        let muted = SpeakerStanding(automatic: true, muted: true, reading: nil)
        XCTAssertEqual(manual, .manual); XCTAssertEqual(muted, .muted)
        XCTAssertNotEqual(manual.label, muted.label)
        XCTAssertEqual(muted.label, "已静音 · 只记不播")
        XCTAssertFalse(manual.label?.contains("静音") ?? true, "手动朗读的说话者没有被静音：\(manual.label ?? "")")
        XCTAssertFalse(manual.spoken.contains("静音"))
        XCTAssertNil(SpeakerStanding(automatic: true, muted: false, reading: nil).label, "自动朗读是常态，行上不加标签")
        XCTAssertEqual(SpeakerStanding(automatic: false, muted: true, reading: .reading), .reading, "正在朗读压过其余状态")
        XCTAssertEqual(SpeakerStanding(automatic: true, muted: true, reading: .paused).label, "朗读已暂停")
    }

    // MARK: #319 平台说话者就是平台默认，不「跟随」自己。
    func testPlatformSpeakerVoiceWordingHasNoFollow() {
        let name: (AgentIdentity) -> String = { _ in "Codex" }
        XCTAssertEqual(InheritanceCopy.voiceChip(source: .platformDefault, voice: "Aoede", speakerName: name, isPlatformSpeaker: true), "平台默认 · Aoede")
        XCTAssertEqual(InheritanceCopy.currentVoice(source: .platformDefault, voice: "Aoede", speakerName: name, isPlatformSpeaker: true), "Aoede（平台默认）")
        XCTAssertEqual(InheritanceCopy.voiceValue(source: .platformDefault, voice: "Aoede", speakerName: name, isPlatformSpeaker: true), "平台默认 · Aoede")
        // A project speaker that falls through to the platform default still follows it.
        XCTAssertEqual(InheritanceCopy.voiceChip(source: .platformDefault, voice: "Aoede", speakerName: name, isPlatformSpeaker: false), "跟随平台默认 · Aoede")
    }

    // MARK: #320 跟随全局／平台的字段不是「自定」；自定不显示角标。
    func testInheritedComboFieldsAreNotCustom() throws {
        let profile = try XCTUnwrap(store.snapshot.agents.first { $0.id == project })
        XCTAssertNil(profile.voice.style); XCTAssertNil(profile.voice.delivery); XCTAssertFalse(profile.overridesVoice)
        XCTAssertEqual(profile.comboSource(.persona, preset: nil, globalShape: nil), .inherited, "人设跟随全局")
        XCTAssertEqual(profile.comboSource(.delivery, preset: nil, globalShape: nil), .custom, "its row already reads 跟随人设, so no badge doubles it")
        XCTAssertEqual(profile.comboSource(.voice, preset: nil, globalShape: nil), .inherited, "音色跟随平台")
        XCTAssertEqual(profile.comboSource(.shape, preset: nil, globalShape: .action), .custom, "播报内容是全局偏好，不算跟随")
        var own = profile; own.voice.style = "sajiao"; own.overridesDefaults = true
        XCTAssertEqual(own.comboSource(.persona, preset: nil, globalShape: nil), .custom)
        XCTAssertEqual(own.comboSource(.voice, preset: nil, globalShape: nil), .custom)
        let platform = try XCTUnwrap(store.snapshot.agents.first { $0.id == codex })
        XCTAssertEqual(platform.comboSource(.voice, preset: nil, globalShape: nil), .custom, "平台说话者的音色就是平台默认，不跟随谁")
        XCTAssertEqual(SourceBadge.title(.inherited), "跟随")
        XCTAssertNil(SourceBadge.title(.custom), "自定不显示角标")
        XCTAssertEqual(SourceBadge.title(.preset("轻快")), "来自轻快")
    }

    // MARK: #321 试听是开关：试听中显示「停止」，再按停止；失败把播放器的原因交给提示。
    func testPreviewTogglesToStopForItsTargetAndReportsRefusals() throws {
        let speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, services: VoiceServices(credentials: MemoryVoiceCredentials()))
        let profile = try XCTUnwrap(store.snapshot.agents.first { $0.id == codex })
        let other = try XCTUnwrap(store.snapshot.agents.first { $0.id == project })
        let preview = SpeakerPreview(profile: profile, player: player, model: model)
        XCTAssertFalse(preview.isPlaying)
        XCTAssertEqual(preview.rowAction(id: "row").title, "试听 Codex")
        preview.toggle()
        XCTAssertTrue(preview.isPlaying)
        XCTAssertEqual(player.previewTarget, PreviewTarget(speaker: codex, delivery: nil))
        XCTAssertEqual(preview.rowAction(id: "row").title, "停止试听 Codex")
        XCTAssertEqual(preview.rowAction(id: "row").symbol, "stop.fill")
        XCTAssertEqual(preview.title("试听当前组合"), "停止")
        // Another delivery of the same speaker is another target: its chip is the one that says stop.
        XCTAssertFalse(SpeakerPreview(profile: profile, player: player, model: model, delivery: "mature").isPlaying)
        XCTAssertFalse(SpeakerPreview(profile: other, player: player, model: model).isPlaying)
        preview.toggle()
        XCTAssertFalse(preview.isPlaying); XCTAssertNil(player.previewTarget)
        XCTAssertEqual(preview.title("试听当前组合"), "试听当前组合")
        // Pressing 试听 on another row while one plays switches to it instead of refusing.
        preview.toggle()
        SpeakerPreview(profile: other, player: player, model: model).toggle()
        XCTAssertEqual(player.previewTarget?.speaker, project)
        XCTAssertTrue(model.notice.isEmpty)
        player.skip()
        // A speaker whose own saved system voice is gone from this Mac cannot be auditioned.
        var unavailable = other; unavailable.overridesDefaults = true; unavailable.voice.voiceID = "missing-system-voice"
        try store.save(unavailable)
        SpeakerPreview(profile: unavailable, player: player, model: model).toggle()
        XCTAssertEqual(model.notice, "指定系统声音不可用", "a refused preview tells the lineup why")
    }

    // MARK: #322 页脚只在有动作提示时出现，提示几秒后自己消失。
    func testNoticeClearsItselfAfterItsLifetime() async throws {
        model.noticeLifetime = .milliseconds(40)
        model.notice = "已为 我的项目 分配不重复音色。"
        XCTAssertEqual(model.notice, "已为 我的项目 分配不重复音色。")
        let cleared = expectation(description: "notice cleared")
        let token = model.$notice.dropFirst().filter(\.isEmpty).first().sink { _ in cleared.fulfill() }
        defer { token.cancel() }
        await fulfillment(of: [cleared], timeout: 2)
        XCTAssertTrue(model.notice.isEmpty)
    }

    func testFooterShowsOnlyActionNotices() throws {
        guard AXIsProcessTrusted() else { throw XCTSkip("Needs Accessibility access for the test runner") }
        model.noticeLifetime = .seconds(30)
        host(LineupView(model: model), size: NSSize(width: 900, height: 600))
        XCTAssertNil(element { $0 == AXID.lineup("notice") }, "the receive standing lives in the sidebar card, not the footer")
        model.notice = "已为 我的项目 分配不重复音色。"
        settle()
        let footer = try XCTUnwrap(element { $0 == AXID.lineup("notice") })
        XCTAssertEqual(attribute(footer, "AXValue") as? String, "已为 我的项目 分配不重复音色。")
        model.notice = ""
        settle()
        XCTAssertNil(element { $0 == AXID.lineup("notice") })
    }

    func testSpeakerRowsNameSelectionAndStanding() throws {
        guard AXIsProcessTrusted() else { throw XCTSkip("Needs Accessibility access for the test runner") }
        var manual = try XCTUnwrap(store.snapshot.agents.first { $0.id == project })
        manual.automatic = false
        try store.save(manual)
        host(LineupView(model: model), size: NSSize(width: 900, height: 600))
        let row = try XCTUnwrap(element { $0 == AXID.child(AXID.lineupRow(project.dragToken), "select") })
        let label = (attribute(row, "AXDescription") as? String) ?? (attribute(row, "AXTitle") as? String)
        XCTAssertEqual(label, "选择 sonori")
        let value = (attribute(row, "AXValue") as? String) ?? ""
        XCTAssertTrue(value.contains("手动朗读"), value)
        XCTAssertFalse(value.contains("静音"), "a manual speaker is not muted: \(value)")
        let platform = try XCTUnwrap(element { $0 == AXID.child(AXID.lineupRow(codex.dragToken), "select") })
        let platformValue = (attribute(platform, "AXValue") as? String) ?? ""
        XCTAssertTrue(platformValue.contains("平台默认 · "), platformValue)
        XCTAssertFalse(platformValue.contains("跟随"), "the platform speaker is the default (#319): \(platformValue)")
    }

    private func host<V: View>(_ view: V, size: NSSize) {
        NSApplication.shared.setActivationPolicy(.accessory)
        NSApplication.shared.finishLaunching()
        let window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(rootView: view)
        window.orderFront(nil)
        windows.append(window)
        settle()
    }
    private func settle() { RunLoop.main.run(until: .now + 1) }
    private func attribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
        var value: CFTypeRef?
        return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
    }
    private func element(_ matches: (String) -> Bool, in element: AXUIElement = AXUIElementCreateApplication(getpid())) -> AXUIElement? {
        if let id = attribute(element, "AXIdentifier") as? String, matches(id) { return element }
        for child in (attribute(element, "AXChildren") as? [AXUIElement]) ?? [] {
            if let found = self.element(matches, in: child) { return found }
        }
        return nil
    }
}
