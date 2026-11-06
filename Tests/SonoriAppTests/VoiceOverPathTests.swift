import XCTest
import SwiftUI
import AppKit
import ApplicationServices
@testable import SonoriApp
@testable import SonoriCore

/// Drives the real accessibility server like VoiceOver does: press, then read the tree back (#168).
@MainActor final class VoiceOverPathTests: XCTestCase {
    private var root: URL!
    private var store: InboxStore!
    private var model: AppModel!
    private var windows: [NSWindow] = []
    private let codex = AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: "a")

    override func setUpWithError() throws {
        guard AXIsProcessTrusted() else { throw XCTSkip("Needs Accessibility access for the test runner") }
        root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriVoiceOver-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        try store.save(AgentProfile(id: codex, name: "甲", voice: store.defaultVoice))
        model = AppModel(store: store, housekeeping: false)
    }
    override func tearDown() {
        windows.forEach { $0.close() }; windows = []
        if let root { try? FileManager.default.removeItem(at: root) }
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
    private func press(_ identifier: String) throws {
        let target = try XCTUnwrap(element { $0 == identifier }, "\(identifier) missing from the accessibility tree")
        XCTAssertEqual(AXUIElementPerformAction(target, kAXPressAction as CFString), .success)
        settle()
    }

    func testVoicePickerOpensWithVoiceOverPress() throws {
        @FocusState var field: LineupSearchField?
        let profile = try XCTUnwrap(store.snapshot.agents.first { $0.id == codex })
        host(LineupVoiceDrawer(profile: profile, model: model, store: store, player: model.player, services: model.voiceServices, searchField: $field, close: {}), size: NSSize(width: 420, height: 900))
        let drawer = AXID.child(AXID.lineupRow(codex.dragToken), "inspector.")
        XCTAssertNotNil(element { $0.hasPrefix(drawer + "voices.") && $0.hasSuffix(".select") }, "voice list starts open so providers like OpenAI are immediately reachable")
        try press(drawer + "voiceDisclosure")
        XCTAssertNil(element { $0.hasPrefix(drawer + "voices.") }, "pressing the disclosure collapses the list")
        try press(drawer + "voiceDisclosure")
        // Before #168 the press reported success but the group stayed shut: no voice could be chosen.
        XCTAssertNotNil(element { $0.hasPrefix(drawer + "voices.") && $0.hasSuffix(".select") })
    }

    func testComboRowsOpenOneAtATimeWithVoiceOverPress() throws {
        @FocusState var field: LineupSearchField?
        let profile = try XCTUnwrap(store.snapshot.agents.first { $0.id == codex })
        host(LineupVoiceDrawer(profile: profile, model: model, store: store, player: model.player, services: model.voiceServices, searchField: $field, close: {}), size: NSSize(width: 420, height: 900))
        let drawer = AXID.child(AXID.lineupRow(codex.dragToken), "inspector.")
        XCTAssertNil(element { $0 == drawer + "style" }, "only the voice row starts open")
        // The rows are hand-drawn buttons: a press that reports success but leaves them shut hides every selector.
        try press(drawer + "combo.persona.toggle")
        XCTAssertNotNil(element { $0 == drawer + "style" })
        XCTAssertNil(element { $0 == drawer + "voiceDisclosure" }, "opening one row closes the other")
    }

    func testPlatformSwitchTogglesWithVoiceOverPress() throws {
        let previous = ShellPreferences.shared.panel
        defer { ShellPreferences.shared.panel = previous }
        ShellPreferences.shared.panel = .sources
        host(ShellSettingsView(model: model), size: NSSize(width: 800, height: 600))
        XCTAssertTrue(model.sourceEnabled("codex"))
        try press(AXID.sourceToggle("codex"))
        XCTAssertFalse(model.sourceEnabled("codex"), "VoiceOver must be able to stop receiving a platform")
    }

    func testSpeakerRowOffersPreviewAndNamesItsVoice() throws {
        host(LineupView(model: model), size: NSSize(width: 900, height: 600))
        let speaker = AXID.child(AXID.lineupRow(AgentIdentity.platformSpeaker("codex").dragToken), "select")
        let row = try XCTUnwrap(element { $0 == speaker })
        var names: CFArray?
        AXUIElementCopyActionNames(row, &names)
        // The hover-only preview button is absent from List rows, so this was the only route.
        XCTAssertTrue(((names as? [String]) ?? []).contains { $0.contains("试听 Codex") }, "\(names as? [String] ?? [])")
        let value = (attribute(row, "AXValue") as? String) ?? ""
        XCTAssertTrue(value.contains("平台默认 · "), "the row names where the voice comes from (#244): \(value)")
        XCTAssertFalse(value.contains("跟随"), "the platform speaker is the platform default (#319): \(value)")
    }
}
