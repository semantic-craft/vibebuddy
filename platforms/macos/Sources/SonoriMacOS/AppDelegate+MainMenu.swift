import AppKit

extension AppDelegate {
    @discardableResult
    public func installMainMenu(into app: NSApplication? = nil) -> NSMenu {
        let mainMenu = NSMenu(title: "MainMenu")

        let appItem = NSMenuItem(title: "VibeBuddy", action: nil, keyEquivalent: "")
        let appMenu = NSMenu(title: "VibeBuddy")
        let aboutItem = NSMenuItem(title: "关于 VibeBuddy", action: #selector(handleMenuAbout(_:)), keyEquivalent: "")
        aboutItem.identifier = NSUserInterfaceItemIdentifier("sonori.mainMenu.about")
        aboutItem.target = self
        appMenu.addItem(aboutItem)
        let checkItem = NSMenuItem(title: "检查更新…", action: #selector(handleMenuCheckUpdates(_:)), keyEquivalent: "")
        checkItem.identifier = NSUserInterfaceItemIdentifier("sonori.mainMenu.checkUpdates")
        checkItem.target = self
        checkUpdatesMenuItem = checkItem
        appMenu.addItem(checkItem)
        appMenu.addItem(.separator())
        appMenu.addItem(makeShortcutItem(title: "设置…", key: ",", modifiers: [.command], action: #selector(handleShortcutSettingsOpen(_:))))
        appMenu.addItem(.separator())
        let quitItem = NSMenuItem(title: "退出 VibeBuddy", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        quitItem.keyEquivalentModifierMask = [.command]
        appMenu.addItem(quitItem)
        appItem.submenu = appMenu
        mainMenu.addItem(appItem)

        // Leave targets nil so the active field editor handles the commands,
        // including the restrictions supplied by NSSecureTextField.
        let edit = NSMenu(title: "编辑")
        edit.addItem(withTitle: "剪切", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "复制", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "粘贴", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "全选", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        mainMenu.addItem(withTitle: "编辑", action: nil, keyEquivalent: "").submenu = edit

        let viewItem = NSMenuItem(title: "视图", action: nil, keyEquivalent: "")
        let viewMenu = NSMenu(title: "视图")
        viewMenu.addItem(makeShortcutItem(title: "阵容", key: "l", modifiers: [.command], action: #selector(handleShortcutLineupToggle(_:))))
        viewMenu.addItem(makeShortcutItem(title: "搜索说话者", key: "f", modifiers: [.command], action: #selector(handleShortcutSearch(_:))))
        viewItem.submenu = viewMenu
        mainMenu.addItem(viewItem)

        let playbackItem = NSMenuItem(title: "播放", action: nil, keyEquivalent: "")
        let playbackMenu = NSMenu(title: "播放")
        playbackMenu.addItem(makeShortcutItem(title: "暂停 / 继续", key: " ", modifiers: [.command, .shift], action: #selector(handleShortcutPlaybackTogglePause(_:))))
        let rightArrow = String(UnicodeScalar(NSRightArrowFunctionKey)!)
        playbackMenu.addItem(makeShortcutItem(title: "跳过当前播报", key: rightArrow, modifiers: [.command, .shift], action: #selector(handleShortcutPlaybackSkip(_:))))
        playbackMenu.addItem(makeShortcutItem(title: "勿扰模式", key: "d", modifiers: [.command, .shift], action: #selector(handleShortcutPlaybackQuiet(_:))))
        playbackItem.submenu = playbackMenu
        mainMenu.addItem(playbackItem)

        installedMenu = mainMenu
        app?.mainMenu = mainMenu
        return mainMenu
    }

    public func invokeShortcutMenuItem(for shortcut: ShellShortcut) -> Bool {
        let menu = installedMenu ?? installMainMenu()
        let action: Selector = switch shortcut {
        case .lineupToggle: #selector(handleShortcutLineupToggle(_:))
        case .settingsOpen: #selector(handleShortcutSettingsOpen(_:))
        case .search: #selector(handleShortcutSearch(_:))
        case .playbackTogglePause: #selector(handleShortcutPlaybackTogglePause(_:))
        case .playbackSkip: #selector(handleShortcutPlaybackSkip(_:))
        case .playbackQuiet: #selector(handleShortcutPlaybackQuiet(_:))
        }
        for top in menu.items {
            if let sub = top.submenu,
               let item = sub.items.first(where: { $0.action == action }) {
                _ = perform(action, with: item)
                return true
            }
        }
        return false
    }

    private func makeShortcutItem(title: String, key: String, modifiers: NSEvent.ModifierFlags, action: Selector) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
        item.keyEquivalentModifierMask = modifiers
        item.target = self
        return item
    }

    @objc private func handleShortcutLineupToggle(_ sender: Any?) { bridge.send(.triggerShortcut(.lineupToggle)) }
    @objc private func handleShortcutSettingsOpen(_ sender: Any?) { bridge.send(.triggerShortcut(.settingsOpen)) }
    @objc private func handleShortcutSearch(_ sender: Any?) { bridge.send(.triggerShortcut(.search)) }
    @objc private func handleShortcutPlaybackTogglePause(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackTogglePause)) }
    @objc private func handleShortcutPlaybackSkip(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackSkip)) }
    @objc private func handleShortcutPlaybackQuiet(_ sender: Any?) { bridge.send(.triggerShortcut(.playbackQuiet)) }
}
