import AppKit
import SwiftUI

// Explicit opt-in acceptance against an isolated inbox. No source monitoring or API work.
@MainActor enum ShellSmokeAcceptance {
    static var started = false
    static func run(model: AppModel, openWindow: OpenWindowAction, openSettings: OpenSettingsAction) async {
        guard ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), !ProcessInfo.processInfo.arguments.contains("--hook-preview"), !started else { return }
        started = true
        var checks: [String: Bool] = [:]
        var skipped: [String: String] = [:]
        var observations: [String: Any] = [:]
        func waitUntil(_ predicate: () -> Bool) async {
            for _ in 0..<100 {
                if predicate() { return }
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
        func hasForegroundWindow(_ check: String) -> Bool {
            let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier
            let key = NSApp.keyWindow
            observations[check + "Environment"] = ["frontmostPID": pid ?? -1, "processID": ProcessInfo.processInfo.processIdentifier, "keyWindow": key?.identifier?.rawValue ?? "none"] as [String: Any]
            guard pid == ProcessInfo.processInfo.processIdentifier, key != nil else {
                skipped[check] = "宿主未授予前台或 keyWindow；无法验证键盘／焦点行为"
                return false
            }
            return true
        }
        var observedKeys = Set<UInt16>()
        let monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            if Thread.isMainThread { MainActor.assumeIsolated { _ = observedKeys.insert(event.keyCode) } }
            return event
        }
        defer { if let monitor { NSEvent.removeMonitor(monitor) } }
        func shellWindows() -> [NSWindow] { NSApp.windows.filter { ($0.identifier?.rawValue == AXID.settingsWindow || $0.identifier?.rawValue == "lineup") } }
        func statusWindows() -> [NSWindow] { NSApp.windows.filter { String(describing: type(of: $0)).contains("StatusBar") } }
        try? await Task.sleep(for: .seconds(1))
        checks["launchAccessory"] = NSApp.activationPolicy() == .accessory
        checks["launchNoShellWindows"] = !shellWindows().contains { $0.isVisible }
        checks["menuBarRegistered"] = !statusWindows().isEmpty
        ShellWindowOpener.open(id: "lineup", using: openWindow)
        await waitUntil { ShellWindowOpener.window(id: "lineup")?.isVisible == true }
        ShellWindowOpener.settings(using: openSettings)
        await waitUntil { ShellWindowOpener.window(id: AXID.settingsWindow)?.isKeyWindow == true }
        observations["initialWindows"] = shellWindows().map { ["id": $0.identifier?.rawValue ?? "", "visible": String($0.isVisible), "key": String($0.isKeyWindow)] }
        checks["bothWindowsOpen"] = shellWindows().filter { $0.isVisible }.count == 2
        checks["windowsRegular"] = NSApp.activationPolicy() == .regular
        let shellKey = NSApp.keyWindow
        if hasForegroundWindow("capsuleObservedActiveShellKey") {
            checks["capsuleObservedActiveShellKey"] = shellWindows().contains { $0 === shellKey }
        }
        model.capsule.show(name: "Stub", text: "检查已聚焦窗口")
        if skipped["capsuleObservedActiveShellKey"] == nil { checks["capsulePreservesActiveShellKey"] = NSApp.keyWindow === shellKey }
        else { skipped["capsulePreservesActiveShellKey"] = "没有已聚焦的 shell 窗口可供比较" }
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
            guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers, timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: NSApp.keyWindow?.windowNumber ?? 0, context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: keyCode) else { return false }
            if characters == " " || characters == "f" {
                // Exercise the real event loop for focus changes and exact-modifier local routing.
                NSApp.postEvent(event, atStart: false)
                return true
            }
            return NSApp.mainMenu?.performKeyEquivalent(with: event) ?? false
        }
        func spaceItems(_ menu: NSMenu?) -> [[String: String]] {
            (menu?.items ?? []).flatMap { item in
                (item.keyEquivalent == " " ? [["title": item.title, "flags": String(item.keyEquivalentModifierMask.rawValue), "enabled": String(item.isEnabled), "action": String(describing: item.action)]] : []) + spaceItems(item.submenu)
            }
        }
        observations["spaceMenuItems"] = spaceItems(NSApp.mainMenu)
        let pausedBefore = model.player.isPaused
        if hasForegroundWindow("pauseShortcutChangesState") {
            observedKeys.remove(49)
            let pauseHandled = sendShortcut(" ", modifiers: [.command, .shift])
            await waitUntil { model.player.isPaused != pausedBefore }
            if pauseHandled && model.player.isPaused == pausedBefore && !observedKeys.contains(49) {
                skipped["pauseShortcutChangesState"] = "投递的快捷键未进入本进程事件队列"
            } else { checks["pauseShortcutChangesState"] = pauseHandled && model.player.isPaused != pausedBefore }
            observations["pauseShortcut"] = ["handled": pauseHandled, "before": pausedBefore, "after": model.player.isPaused, "status": model.player.status]
            if model.player.isPaused != pausedBefore {
                _ = sendShortcut(" ", modifiers: [.command, .shift])
                await waitUntil { model.player.isPaused == pausedBefore }
            }
        }
        let quietBefore = model.manualDoNotDisturb
        let quietHandled = sendShortcut("d", modifiers: [.command, .shift])
        await waitUntil { model.manualDoNotDisturb != quietBefore }
        checks["quietShortcutChangesState"] = quietHandled && model.manualDoNotDisturb != quietBefore
        _ = sendShortcut("d", modifiers: [.command, .shift])
        await waitUntil { model.manualDoNotDisturb == quietBefore }
        checks["skipShortcutHandled"] = sendShortcut(String(UnicodeScalar(NSRightArrowFunctionKey)!), modifiers: [.command, .shift])
        if ProcessInfo.processInfo.arguments.contains("--lineup-preview") {
            ShellWindowOpener.open(id: "lineup", using: openWindow)
            await waitUntil { ShellWindowOpener.window(id: "lineup")?.isKeyWindow == true }
            func searchEnabled(_ menu: NSMenu?) -> Bool {
                menu?.items.contains { ($0.keyEquivalent == "f" && $0.keyEquivalentModifierMask == .command && $0.isEnabled) || searchEnabled($0.submenu) } ?? false
            }
            await waitUntil { searchEnabled(NSApp.mainMenu) }
            observations["searchWindowBefore"] = NSApp.keyWindow?.identifier?.rawValue ?? "none"
            observations["searchMainWindowBefore"] = NSApp.mainWindow?.identifier?.rawValue ?? "none"
            if hasForegroundWindow("searchShortcutFocusesText") {
                // Register after the lineup's handler so an in-app consumed event is
                // still observed. A focus regression must fail, not become a skip.
                let searchMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
                    if Thread.isMainThread { MainActor.assumeIsolated { _ = observedKeys.insert(event.keyCode) } }
                    return event
                }
                defer { if let searchMonitor { NSEvent.removeMonitor(searchMonitor) } }
                observedKeys.remove(3)
                let searchHandled = sendShortcut("f", modifiers: .command)
                await waitUntil { NSApp.keyWindow?.firstResponder is NSTextView }
                if searchHandled && !(NSApp.keyWindow?.firstResponder is NSTextView) && !observedKeys.contains(3) {
                    skipped["searchShortcutFocusesText"] = "投递的快捷键未进入本进程事件队列"
                } else { checks["searchShortcutFocusesText"] = searchHandled && NSApp.keyWindow?.firstResponder is NSTextView }
                observations["searchShortcut"] = ["handled": searchHandled, "window": NSApp.keyWindow?.identifier?.rawValue ?? "none", "responder": String(describing: NSApp.keyWindow?.firstResponder)]
            }
            // Esc belongs to the responder chain / drawer's onExitCommand, not a menu.
            if let escape = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: NSApp.keyWindow?.windowNumber ?? 0, context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 53) {
                NSApp.sendEvent(escape)
            }
            ShellWindowOpener.settings(using: openSettings)
            try? await Task.sleep(for: .milliseconds(200))
        }
        // Both shell windows share the unified toolbar so sidebar and detail chrome line up.
        checks["shellToolbarsUnified"] = shellWindows().allSatisfy { $0.toolbarStyle == .unified }
        checks["settingsZoomDisabled"] = shellWindows().first { $0.identifier?.rawValue == AXID.settingsWindow }?.standardWindowButton(.zoomButton)?.isEnabled == false
        ShellPreferences.shared.panel = .voices
        try? await Task.sleep(for: .milliseconds(300))
        checks["settingsPanelTitle"] = shellWindows().contains { $0.identifier?.rawValue == AXID.settingsWindow && $0.title == SettingsPanel.voices.title }
        ShellPreferences.shared.panel = .sources
        await waitUntil { shellWindows().contains { $0.identifier?.rawValue == AXID.settingsWindow && $0.title == SettingsPanel.sources.title } }
        observations["sourceSettingsTitle"] = SettingsPanel.sources.title
        checks["sourceSettingsPanelTitle"] = shellWindows().contains { $0.identifier?.rawValue == AXID.settingsWindow && $0.title == SettingsPanel.sources.title && $0.isVisible }
        checks.merge(await runPanelAndToolbarChecks(model: model)) { _, value in value }
        ShellPreferences.shared.panel = .voices
        await waitUntil { shellWindows().contains { $0.identifier?.rawValue == AXID.settingsWindow && $0.title == SettingsPanel.voices.title } }
        for window in shellWindows() { window.performClose(nil) }
        try? await Task.sleep(for: .milliseconds(500))
        checks["closeAllAccessory"] = NSApp.activationPolicy() == .accessory
        checks["closeAllMenuBarRetained"] = !statusWindows().isEmpty
        // Reopen real SwiftUI windows through the same action as menu/shortcuts.
        ShellWindowOpener.open(id: "lineup", using: openWindow)
        ShellWindowOpener.settings(using: openSettings)
        try? await Task.sleep(for: .milliseconds(500))
        shellWindows().first { $0.identifier?.rawValue == "lineup" }?.performClose(nil)
        checks["reopenOneClosedKeepsDock"] = NSApp.activationPolicy() == .regular && shellWindows().contains { $0.identifier?.rawValue == AXID.settingsWindow && $0.isVisible }
        shellWindows().first { $0.identifier?.rawValue == AXID.settingsWindow }?.performClose(nil)
        try? await Task.sleep(for: .milliseconds(500))
        checks["reopenAllClosedHidesDock"] = NSApp.activationPolicy() == .accessory
        checks["reopenMenuBarRetained"] = !statusWindows().isEmpty
        _ = NSApp.delegate?.applicationShouldHandleReopen?(NSApp, hasVisibleWindows: false)
        try? await Task.sleep(for: .milliseconds(500))
        checks["applicationReopenShowsLineup"] = shellWindows().contains { $0.identifier?.rawValue == "lineup" && $0.isVisible }
        ShellWindowOpener.settings(using: openSettings)
        try? await Task.sleep(for: .milliseconds(500))
        checks["settingsPanelRemembered"] = shellWindows().contains { $0.identifier?.rawValue == AXID.settingsWindow && $0.title == SettingsPanel.voices.title }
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
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("sonori-m1-smoke-\(ProcessInfo.processInfo.processIdentifier).json")
        if ProcessInfo.processInfo.arguments.contains("--lineup-preview") {
            ShellWindowOpener.open(id: "lineup", using: openWindow)
            await waitUntil { ShellWindowOpener.window(id: "lineup")?.isKeyWindow == true }
            let preview = ShellWindowOpener.window(id: "lineup")
            ShellWindowOpener.open(id: "lineup", using: openWindow)
            ShellWindowOpener.open(id: "lineup", using: openWindow)
            try? await Task.sleep(for: .milliseconds(300))
            checks["previewReusesLineupWindow"] = preview != nil && preview === ShellWindowOpener.window(id: "lineup") && preview?.isVisible == true && NSApp.windows.filter { $0.identifier?.rawValue == "lineup" }.count == 1
        }
        var results = checks.mapValues { $0 ? "passed" : "failed" }
        for name in skipped.keys { results[name] = "skipped" }
        if let data = try? JSONSerialization.data(withJSONObject: ["skipReasons": skipped, "processID": ProcessInfo.processInfo.processIdentifier, "verificationDomain": (try? VerificationRuntime.session.get())?.domain ?? "", "checks": results, "observations": observations], options: [.prettyPrinted, .sortedKeys]) { try? data.write(to: url) }
        // Optional native-view evidence. Capture only our own status item, never
        // the desktop or other apps. File names use application/system appearance;
        // the menu bar can independently stay dark over a dark wallpaper.
        if ProcessInfo.processInfo.arguments.contains("--menu-bar-capture") {
            var captured = Set<String>()
            for _ in 0..<180 where captured.count < 2 {
                if let window = statusWindows().first, let view = window.contentView {
                    let mode = NSApp.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? "dark" : "light"
                    if !captured.contains(mode), let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds) {
                        view.cacheDisplay(in: view.bounds, to: bitmap)
                        if let png = bitmap.representation(using: .png, properties: [:]) {
                            let image = url.deletingLastPathComponent().appendingPathComponent("sonori-menu-\(ProcessInfo.processInfo.processIdentifier)-\(mode).png")
                            try? png.write(to: image)
                            captured.insert(mode)
                        }
                    }
                }
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }

    private static func identifiers(_ root: Any) -> Set<String> {
        guard let element = root as? NSObject else { return [] }
        var result = Set<String>()
        let identifier = NSSelectorFromString("accessibilityIdentifier")
        if element.responds(to: identifier), let id = element.perform(identifier)?.takeUnretainedValue() as? String { result.insert(id) }
        let children = NSSelectorFromString("accessibilityChildren")
        if element.responds(to: children), let values = element.perform(children)?.takeUnretainedValue() as? [Any] {
            for child in values { result.formUnion(identifiers(child)) }
        }
        return result
    }

    private static func runPanelAndToolbarChecks(model: AppModel) async -> [String: Bool] {
        var checks: [String: Bool] = [:]
        ShellPreferences.shared.panel = .voices
        try? await Task.sleep(for: .milliseconds(400))
        let settings = ShellWindowOpener.window(id: AXID.settingsWindow)
        checks["summaryPanelTitle"] = settings?.title == SettingsPanel.voices.title
        checks["summaryConnectionControl"] = settings.map { identifiers($0).contains(AXID.summaryConnect) } ?? false
        let lineup = ShellWindowOpener.window(id: "lineup")
        let lineupIDs = lineup.map(identifiers) ?? []
        checks["lineupNewGroupToolbar"] = lineupIDs.contains(AXID.lineup("newGroup"))
        let panel = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 300, height: 520), styleMask: [.titled], backing: .buffered, defer: false)
        panel.isReleasedWhenClosed = false
        panel.contentView = NSHostingView(rootView: MenuBarPanel(model: model, store: model.store, player: model.player))
        panel.orderFront(nil)
        try? await Task.sleep(for: .milliseconds(300))
        checks["menuPanelPlaybackControls"] = Set([AXID.panelPause, AXID.panelSkip, AXID.panelQuiet, AXID.panelQuit]).isSubset(of: identifiers(panel))
        panel.close()
        return checks
    }
}
