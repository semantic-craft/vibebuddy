import AppKit
import SwiftUI

// Explicit opt-in acceptance against an isolated inbox. No source monitoring or API work.
@MainActor enum ShellSmokeAcceptance {
    static var started = false
    static func run(model: AppModel, openWindow: OpenWindowAction, openSettings: OpenSettingsAction) async {
        guard ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), !started else { return }
        started = true
        var checks: [String: Bool] = [:]
        var observations: [String: Any] = [:]
        func waitUntil(_ predicate: () -> Bool) async {
            for _ in 0..<100 {
                if predicate() { return }
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
        func shellWindows() -> [NSWindow] { NSApp.windows.filter { ($0.identifier?.rawValue == "sonori-settings" || $0.identifier?.rawValue == "lineup") } }
        func statusWindows() -> [NSWindow] { NSApp.windows.filter { String(describing: type(of: $0)).contains("StatusBar") } }
        try? await Task.sleep(for: .seconds(1))
        checks["launchAccessory"] = NSApp.activationPolicy() == .accessory
        checks["launchNoShellWindows"] = !shellWindows().contains { $0.isVisible }
        checks["menuBarRegistered"] = !statusWindows().isEmpty
        ShellWindowOpener.open(id: "lineup", using: openWindow)
        await waitUntil { ShellWindowOpener.window(id: "lineup")?.isVisible == true }
        ShellWindowOpener.settings(using: openSettings)
        await waitUntil { ShellWindowOpener.window(id: "sonori-settings")?.isKeyWindow == true }
        observations["initialWindows"] = shellWindows().map { ["id": $0.identifier?.rawValue ?? "", "visible": String($0.isVisible), "key": String($0.isKeyWindow)] }
        checks["bothWindowsOpen"] = shellWindows().filter { $0.isVisible }.count == 2
        checks["windowsRegular"] = NSApp.activationPolicy() == .regular
        let shellKey = NSApp.keyWindow
        checks["capsuleObservedActiveShellKey"] = shellKey != nil && shellWindows().contains { $0 === shellKey }
        model.capsule.show(name: "Stub", text: "检查已聚焦窗口")
        checks["capsulePreservesActiveShellKey"] = NSApp.keyWindow === shellKey
        model.capsule.hide()
        func command(_ menu: NSMenu?, title: String, key: String, modifiers: NSEvent.ModifierFlags = .command) -> Bool {
            guard let menu else { return false }
            return menu.items.contains { item in
                (item.title == title && item.keyEquivalent == key && item.keyEquivalentModifierMask.intersection([.command, .shift, .control, .option]) == modifiers) || command(item.submenu, title: title, key: key, modifiers: modifiers)
            }
        }
        checks["searchCommandF"] = command(NSApp.mainMenu, title: "搜索", key: "f")
        func escapeCommand(_ menu: NSMenu?) -> Bool {
            menu?.items.contains { ($0.title == "关闭声音侧栏" && $0.keyEquivalent == "\u{1b}" && $0.keyEquivalentModifierMask.isEmpty) || escapeCommand($0.submenu) } ?? false
        }
        checks["noGlobalDrawerEscapeCommand"] = !escapeCommand(NSApp.mainMenu)
        checks["lineupCommandL"] = command(NSApp.mainMenu, title: "阵容…", key: "l")
        checks["settingsCommandComma"] = command(NSApp.mainMenu, title: "设置…", key: ",")
        checks["playbackPauseShortcut"] = command(NSApp.mainMenu, title: model.player.isPaused ? "继续" : "暂停", key: " ", modifiers: [.command, .shift])
        checks["playbackSkipShortcut"] = command(NSApp.mainMenu, title: "跳过", key: String(UnicodeScalar(NSRightArrowFunctionKey)!), modifiers: [.command, .shift])
        checks["playbackQuietShortcut"] = command(NSApp.mainMenu, title: "勿扰", key: "d", modifiers: [.command, .shift])
        func sendShortcut(_ characters: String, modifiers: NSEvent.ModifierFlags) -> Bool {
            // AppKit uses the physical key code for Space; zero represents the A key.
            let keyCode: UInt16 = switch characters {
            case " ": 49
            case "f": 3
            case "d": 2
            case String(UnicodeScalar(NSRightArrowFunctionKey)!): 124
            default: 0
            }
            guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: 0, windowNumber: NSApp.keyWindow?.windowNumber ?? 0, context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: keyCode) else { return false }
            return NSApp.mainMenu?.performKeyEquivalent(with: event) ?? false
        }
        let pausedBefore = model.player.isPaused
        let pauseHandled = sendShortcut(" ", modifiers: [.command, .shift])
        try? await Task.sleep(for: .milliseconds(100))
        checks["pauseShortcutChangesState"] = pauseHandled && model.player.isPaused != pausedBefore
        observations["pauseShortcut"] = ["handled": pauseHandled, "before": pausedBefore, "after": model.player.isPaused]
        _ = sendShortcut(" ", modifiers: [.command, .shift])
        let quietBefore = model.manualDoNotDisturb
        let quietHandled = sendShortcut("d", modifiers: [.command, .shift])
        try? await Task.sleep(for: .milliseconds(100))
        checks["quietShortcutChangesState"] = quietHandled && model.manualDoNotDisturb != quietBefore
        _ = sendShortcut("d", modifiers: [.command, .shift])
        checks["skipShortcutHandled"] = sendShortcut(String(UnicodeScalar(NSRightArrowFunctionKey)!), modifiers: [.command, .shift])
        if ProcessInfo.processInfo.arguments.contains("--lineup-preview") {
            ShellWindowOpener.open(id: "lineup", using: openWindow)
            try? await Task.sleep(for: .milliseconds(300))
            let searchHandled = sendShortcut("f", modifiers: .command)
            try? await Task.sleep(for: .milliseconds(200))
            checks["searchShortcutFocusesText"] = searchHandled && NSApp.keyWindow?.firstResponder is NSTextView
            // Esc belongs to the responder chain / drawer's onExitCommand, not a menu.
            if let escape = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: NSApp.keyWindow?.windowNumber ?? 0, context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 53) {
                NSApp.sendEvent(escape)
            }
            ShellWindowOpener.settings(using: openSettings)
            try? await Task.sleep(for: .milliseconds(200))
        }
        checks["settingsZoomDisabled"] = shellWindows().first { $0.identifier?.rawValue == "sonori-settings" }?.standardWindowButton(.zoomButton)?.isEnabled == false
        ShellPreferences.shared.panel = .voices
        try? await Task.sleep(for: .milliseconds(300))
        checks["settingsPanelTitle"] = shellWindows().contains { $0.identifier?.rawValue == "sonori-settings" && $0.title == SettingsPanel.voices.title }
        for window in shellWindows() { window.performClose(nil) }
        try? await Task.sleep(for: .milliseconds(500))
        checks["closeAllAccessory"] = NSApp.activationPolicy() == .accessory
        checks["closeAllMenuBarRetained"] = !statusWindows().isEmpty
        // Reopen real SwiftUI windows through the same action as menu/shortcuts.
        ShellWindowOpener.open(id: "lineup", using: openWindow)
        ShellWindowOpener.settings(using: openSettings)
        try? await Task.sleep(for: .milliseconds(500))
        shellWindows().first { $0.identifier?.rawValue == "lineup" }?.performClose(nil)
        checks["reopenOneClosedKeepsDock"] = NSApp.activationPolicy() == .regular && shellWindows().contains { $0.identifier?.rawValue == "sonori-settings" && $0.isVisible }
        shellWindows().first { $0.identifier?.rawValue == "sonori-settings" }?.performClose(nil)
        try? await Task.sleep(for: .milliseconds(500))
        checks["reopenAllClosedHidesDock"] = NSApp.activationPolicy() == .accessory
        checks["reopenMenuBarRetained"] = !statusWindows().isEmpty
        _ = NSApp.delegate?.applicationShouldHandleReopen?(NSApp, hasVisibleWindows: false)
        try? await Task.sleep(for: .milliseconds(500))
        checks["applicationReopenShowsLineup"] = shellWindows().contains { $0.identifier?.rawValue == "lineup" && $0.isVisible }
        ShellWindowOpener.settings(using: openSettings)
        try? await Task.sleep(for: .milliseconds(500))
        checks["settingsPanelRemembered"] = shellWindows().contains { $0.identifier?.rawValue == "sonori-settings" && $0.title == SettingsPanel.voices.title }
        ShellPreferences.shared.showMenuBar = false
        for window in shellWindows() { window.performClose(nil) }
        try? await Task.sleep(for: .milliseconds(500))
        checks["hiddenMenuBarKeepsDock"] = NSApp.activationPolicy() == .regular
        ShellPreferences.shared.showMenuBar = true
        try? await Task.sleep(for: .milliseconds(500))
        checks["restoredMenuBarHidesDock"] = NSApp.activationPolicy() == .accessory
        ShellPreferences.shared.panel = .general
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
        if ProcessInfo.processInfo.arguments.contains("--lineup-preview") {
            ShellWindowOpener.open(id: "lineup", using: openWindow)
            await waitUntil { ShellWindowOpener.window(id: "lineup")?.isKeyWindow == true }
            let preview = ShellWindowOpener.window(id: "lineup")
            ShellWindowOpener.open(id: "lineup", using: openWindow)
            ShellWindowOpener.open(id: "lineup", using: openWindow)
            try? await Task.sleep(for: .milliseconds(300))
            checks["previewReusesLineupWindow"] = preview != nil && preview === ShellWindowOpener.window(id: "lineup") && preview?.isVisible == true && NSApp.windows.filter { $0.identifier?.rawValue == "lineup" }.count == 1
        }
        if let data = try? JSONSerialization.data(withJSONObject: ["processID": ProcessInfo.processInfo.processIdentifier, "checks": checks, "observations": observations], options: [.prettyPrinted, .sortedKeys]) { try? data.write(to: url) }
    }
}
