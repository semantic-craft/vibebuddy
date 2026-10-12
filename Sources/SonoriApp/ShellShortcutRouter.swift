import AppKit

/// AppKit can match shifted Space against a preceding unshifted Emoji command.
/// Route this app's one whitespace shortcut by exact modifiers, using its registered menu action.
@MainActor enum ShellShortcutRouter {
    nonisolated static func handle(_ event: NSEvent) -> NSEvent? {
        // AppKit normally calls local monitors on main. If that contract changes,
        // pass through instead of trapping or synchronously hopping to main.
        guard Thread.isMainThread, event.type == .keyDown else { return event }
        let keyCode = event.keyCode, flags = event.modifierFlags
        let handled = MainActor.assumeIsolated { perform(keyCode: keyCode, flags: flags, menu: NSApp.mainMenu) }
        return handled ? nil : event
    }
    static func perform(_ event: NSEvent, menu: NSMenu?) -> Bool {
        guard event.type == .keyDown else { return false }
        return perform(keyCode: event.keyCode, flags: event.modifierFlags, menu: menu)
    }
    private static func perform(keyCode: UInt16, flags: NSEvent.ModifierFlags, menu: NSMenu?) -> Bool {
        let modifiers = flags.intersection([.command, .shift, .control, .option])
        guard keyCode == 49, modifiers == [.command, .shift] else { return false }
        func invoke(_ menu: NSMenu?) -> Bool {
            guard let menu else { return false }
            for (index, item) in menu.items.enumerated() {
                if item.keyEquivalent == " ", item.keyEquivalentModifierMask.intersection([.command, .shift, .control, .option]) == modifiers, item.isEnabled {
                    menu.performActionForItem(at: index)
                    return true
                }
                if invoke(item.submenu) { return true }
            }
            return false
        }
        return invoke(menu)
    }
}
