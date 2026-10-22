import XCTest
import SwiftUI
import AppKit
import ApplicationServices
@testable import SonoriApp
@testable import SonoriCore

/// An identifier set on a container that is not itself an accessibility element (`Group`, a plain
/// row `HStack`) lands on the children and hides their own identifiers (#325, #328). These read the
/// real accessibility tree back, the way VoiceOver and the QA scripts do.
@MainActor final class AXIdentifierContainerTests: XCTestCase {
    private var root: URL!
    private var store: InboxStore!
    private var model: AppModel!
    private var windows: [NSWindow] = []

    override func setUpWithError() throws {
        guard AXIsProcessTrusted() else { throw XCTSkip("Needs Accessibility access for the test runner") }
        root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriAXContainers-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        model = AppModel(store: store, housekeeping: false)
    }
    override func tearDown() {
        windows.forEach { $0.close() }; windows = []
        if let root { try? FileManager.default.removeItem(at: root) }
    }

    /// #325: the page identifier sat on a `Group`, so in the detail state it replaced the back button's own.
    func testPlatformDetailBackButtonKeepsItsIdentifier() throws {
        let previous = ShellPreferences.shared.sourceDetail
        defer { ShellPreferences.shared.sourceDetail = previous }
        ShellPreferences.shared.sourceDetail = "codex"
        host(SourceSettingsView(model: model, store: store), size: NSSize(width: 800, height: 600))
        let back = try XCTUnwrap(element { $0 == AXID.settings("platforms.back") }, "the back button must keep its own identifier")
        XCTAssertEqual(attribute(back, "AXRole") as? String, "AXButton")
        XCTAssertEqual(AXUIElementPerformAction(back, kAXPressAction as CFString), .success)
        settle()
        XCTAssertNil(ShellPreferences.shared.sourceDetail, "pressing the back button returns to the platform list")
        XCTAssertNotNil(element { $0 == AXID.sourceSettings }, "the list state still names the page")
        XCTAssertNotNil(element { $0 == AXID.sourceDetail("codex") })
    }

    /// #328: the preset row's identifier replaced its 「套用」 button's, so a script could not pick a pack.
    func testPresetApplyButtonsKeepTheirIdentifiers() throws {
        let presets = model.voiceDirectory.snapshot.presets.map(\.0)
        XCTAssertFalse(presets.isEmpty, "the directory ships preset packs")
        host(DepartmentPresets(department: "QA", model: model, store: store, embedded: true), size: NSSize(width: 520, height: 520))
        for name in presets {
            let apply = try XCTUnwrap(element { $0 == AXID.child(AXID.lineupPreset(name), "apply") }, "\(name): the row must not take over its button's identifier")
            XCTAssertEqual(attribute(apply, "AXRole") as? String, "AXButton")
        }
        XCTAssertNotNil(element { $0 == AXID.lineupPreset(presets[0]) }, "the row itself stays locatable")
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
