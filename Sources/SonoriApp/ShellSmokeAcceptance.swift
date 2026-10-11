import AppKit
import SwiftUI

// Explicit opt-in acceptance against an isolated inbox. No source monitoring or API work.
@MainActor enum ShellSmokeAcceptance {
    static var started = false
    static func run(model: AppModel, openWindow: OpenWindowAction) async {
        guard ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), !started else { return }
        started = true
        var checks: [String: Bool] = [:]
        func shellWindows() -> [NSWindow] { NSApp.windows.filter { ["阵容", "设置"].contains($0.title) } }
        func statusWindows() -> [NSWindow] { NSApp.windows.filter { String(describing: type(of: $0)).contains("StatusBar") } }
        try? await Task.sleep(for: .seconds(1))
        checks["launchAccessory"] = NSApp.activationPolicy() == .accessory
        checks["launchNoShellWindows"] = !shellWindows().contains { $0.isVisible }
        checks["menuBarRegistered"] = !statusWindows().isEmpty
        NSApp.setActivationPolicy(.regular)
        openWindow(id: "lineup")
        openWindow(id: "preferences")
        try? await Task.sleep(for: .seconds(1))
        checks["bothWindowsOpen"] = shellWindows().filter { $0.isVisible }.count == 2
        checks["windowsRegular"] = NSApp.activationPolicy() == .regular
        func command(_ menu: NSMenu?, title: String, key: String) -> Bool {
            guard let menu else { return false }
            return menu.items.contains { item in
                (item.title == title && item.keyEquivalent == key && item.keyEquivalentModifierMask.contains(.command)) || command(item.submenu, title: title, key: key)
            }
        }
        checks["lineupCommandL"] = command(NSApp.mainMenu, title: "阵容…", key: "l")
        checks["settingsCommandComma"] = command(NSApp.mainMenu, title: "设置…", key: ",")
        for window in shellWindows() { window.performClose(nil) }
        try? await Task.sleep(for: .milliseconds(500))
        checks["closeAllAccessory"] = NSApp.activationPolicy() == .accessory
        checks["closeAllMenuBarRetained"] = !statusWindows().isEmpty
        let previousKey = NSApp.keyWindow
        let previousFront = NSWorkspace.shared.frontmostApplication?.processIdentifier
        model.capsule.show(name: "Stub", text: "隔离回报")
        checks["capsulePreservesKeyWindow"] = NSApp.keyWindow == previousKey
        checks["capsulePreservesForeground"] = NSWorkspace.shared.frontmostApplication?.processIdentifier == previousFront
        checks["capsuleCannotBecomeKey"] = !model.capsule.panel.canBecomeKey && !model.capsule.panel.canBecomeMain
        model.manualDoNotDisturb = true
        checks["doNotDisturbHidesCapsule"] = !model.capsule.panel.isVisible
        model.manualDoNotDisturb = false
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("sonori-m1-smoke.json")
        if let data = try? JSONSerialization.data(withJSONObject: checks, options: [.prettyPrinted, .sortedKeys]) { try? data.write(to: url) }
    }
}
