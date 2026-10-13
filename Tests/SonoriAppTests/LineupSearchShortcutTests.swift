import AppKit
import XCTest
@testable import SonoriApp

@MainActor final class LineupSearchShortcutTests: XCTestCase {
    func testSearchStaysInItsWindowAndDoesNotStealModifiedShortcuts() throws {
        _ = NSApplication.shared
        let lineup = NSWindow(contentRect: .zero, styleMask: [.titled], backing: .buffered, defer: true)
        let settings = NSWindow(contentRect: .zero, styleMask: [.titled], backing: .buffered, defer: true)
        let view = LineupSearchShortcutView()
        lineup.contentView = view
        defer { view.stop() }
        var calls = 0
        view.search = { calls += 1 }
        func event(_ flags: NSEvent.ModifierFlags, code: UInt16 = 3) throws -> NSEvent {
            try XCTUnwrap(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0, context: nil, characters: "f", charactersIgnoringModifiers: "f", isARepeat: false, keyCode: code))
        }
        XCTAssertFalse(view.handle(try event(.command), keyWindow: settings))
        XCTAssertFalse(view.handle(try event(.command), keyWindow: nil))
        for flags: NSEvent.ModifierFlags in [[], [.command, .shift], [.command, .control], [.command, .option]] {
            XCTAssertFalse(view.handle(try event(flags), keyWindow: lineup))
        }
        XCTAssertFalse(view.handle(try event(.command, code: 0), keyWindow: lineup))
        XCTAssertEqual(calls, 0)
        XCTAssertTrue(view.handle(try event(.command), keyWindow: lineup))
        XCTAssertTrue(view.handle(try event([.command, .capsLock]), keyWindow: lineup))
        XCTAssertEqual(calls, 2)
        lineup.contentView = nil
        XCTAssertFalse(view.handle(try event(.command), keyWindow: lineup))
        XCTAssertEqual(calls, 2)
    }
}
