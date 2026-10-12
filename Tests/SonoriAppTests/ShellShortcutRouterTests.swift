import AppKit
import XCTest
@testable import SonoriApp

@MainActor private final class ShortcutTarget: NSObject {
    var calls = 0
    @objc func invoke(_ sender: Any?) { calls += 1 }
}

@MainActor final class ShellShortcutRouterTests: XCTestCase {
    func event(_ flags: NSEvent.ModifierFlags, code: UInt16 = 49) throws -> NSEvent {
        try XCTUnwrap(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0, context: nil, characters: " ", charactersIgnoringModifiers: " ", isARepeat: false, keyCode: code))
    }
    func testExactModifiersChoosePlaybackInsteadOfEarlierUnshiftedSpace() throws {
        _ = NSApplication.shared // Menu actions require an application even when this suite runs alone.
        let menu = NSMenu(); menu.autoenablesItems = false
        let emoji = ShortcutTarget(), playback = ShortcutTarget()
        let first = NSMenuItem(title: "Fixture Emoji", action: #selector(ShortcutTarget.invoke(_:)), keyEquivalent: " ")
        first.target = emoji; first.keyEquivalentModifierMask = .command; menu.addItem(first)
        let second = NSMenuItem(title: "Fixture Playback", action: #selector(ShortcutTarget.invoke(_:)), keyEquivalent: " ")
        second.target = playback; second.keyEquivalentModifierMask = [.command, .shift]; menu.addItem(second)
        XCTAssertTrue(ShellShortcutRouter.perform(try event([.command, .shift]), menu: menu))
        XCTAssertEqual(playback.calls, 1); XCTAssertEqual(emoji.calls, 0)
        XCTAssertFalse(ShellShortcutRouter.perform(try event(.command), menu: menu))
        XCTAssertFalse(ShellShortcutRouter.perform(try event([.command, .control]), menu: menu))
        XCTAssertFalse(ShellShortcutRouter.perform(try event([.command, .shift], code: 0), menu: menu))
        second.isEnabled = false
        XCTAssertFalse(ShellShortcutRouter.perform(try event([.command, .shift]), menu: menu))
        XCTAssertEqual(playback.calls, 1)
    }
    func testOffMainMonitorPassesEventThroughWithoutActorTrap() async {
        let passed = await Task.detached {
            guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.command, .shift], timestamp: 0, windowNumber: 0, context: nil, characters: " ", charactersIgnoringModifiers: " ", isARepeat: false, keyCode: 49) else { return false }
            return ShellShortcutRouter.handle(event) === event
        }.value
        XCTAssertTrue(passed)
    }

}
