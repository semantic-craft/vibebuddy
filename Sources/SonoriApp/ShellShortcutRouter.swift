import AppKit

/// AppKit can match shifted Space against a preceding unshifted Emoji command.
/// Route this app's one whitespace shortcut by exact modifiers, using its registered menu action.
@MainActor enum ShellShortcutRouter {
    static func perform(_ event: NSEvent, menu: NSMenu?) -> Bool {
        let modifiers = event.modifierFlags.intersection([.command, .shift, .control, .option])
        guard event.type == .keyDown, event.keyCode == 49, modifiers == [.command, .shift] else { return false }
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
