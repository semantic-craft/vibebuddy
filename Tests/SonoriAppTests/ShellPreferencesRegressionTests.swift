import AppKit
import XCTest
@testable import SonoriApp

// Spy on actual preference writes; no persistent domain or production preferences.
private final class PreferenceWrites: UserDefaults, @unchecked Sendable {
    var writes: [String] = []
    override func object(forKey defaultName: String) -> Any? { nil }
    override func string(forKey defaultName: String) -> String? { nil }
    override func set(_ value: Any?, forKey defaultName: String) { writes.append(defaultName) }
    override func set(_ value: Bool, forKey defaultName: String) { writes.append(defaultName) }
}

@MainActor final class ShellPreferencesRegressionTests: XCTestCase {
    func testEarlyReopenWaitsForSavedActionWithoutLookingAtMenus() async {
        let delegate = AppDelegate()
        var opens = 0
        XCTAssertFalse(delegate.applicationShouldHandleReopen(NSApplication.shared, hasVisibleWindows: false))
        delegate.registerReopenAction { opens += 1 }
        await Task.yield()
        XCTAssertEqual(opens, 1)
        delegate.registerReopenAction { opens += 10 }
        XCTAssertFalse(delegate.applicationShouldHandleReopen(NSApplication.shared, hasVisibleWindows: true))
        XCTAssertEqual(opens, 11)
    }

    func testRepeatedBindingEchoDoesNotPersistOrChangeActivation() {
        let defaults = PreferenceWrites()
        var policy = NSApplication.ActivationPolicy.regular
        var changes = 0
        let preferences = ShellPreferences(defaults: defaults,
            currentActivationPolicy: { policy },
            setActivationPolicy: { policy = $0; changes += 1 }, hasVisibleWindows: { false })
        for _ in 0..<100 {
            preferences.showMenuBar = true
            preferences.panel = .general
        }
        XCTAssertTrue(defaults.writes.isEmpty)
        XCTAssertEqual(changes, 0)
        XCTAssertEqual(policy, .regular, "KVO 的同值回写不得把正在打开的窗口切回 accessory")
        preferences.panel = .voices
        preferences.panel = .voices
        XCTAssertEqual(defaults.writes, ["settingsPanel"])
    }

    func testRefreshDoesNotReapplyAnAlreadySatisfiedPolicy() {
        let defaults = PreferenceWrites()
        var policy = NSApplication.ActivationPolicy.accessory
        var changes = 0
        let preferences = ShellPreferences(defaults: defaults,
            currentActivationPolicy: { policy },
            setActivationPolicy: { policy = $0; changes += 1 }, hasVisibleWindows: { false })
        preferences.refreshActivation()
        XCTAssertEqual(changes, 0)
        preferences.showMenuBar = false
        preferences.refreshActivation()
        XCTAssertEqual(policy, .regular)
        XCTAssertEqual(changes, 1)
        preferences.showMenuBar = true
        preferences.refreshActivation()
        XCTAssertEqual(policy, .accessory)
        XCTAssertEqual(changes, 2)
        XCTAssertEqual(defaults.writes, ["showMenuBar", "showMenuBar"])
    }

    func testSynchronousKVOEchoDoesNotReenterActivationSetter() {
        let defaults = PreferenceWrites()
        var policy = NSApplication.ActivationPolicy.accessory
        var changes = 0
        var preferences: ShellPreferences!
        preferences = ShellPreferences(defaults: defaults,
            currentActivationPolicy: { policy },
            setActivationPolicy: { newPolicy in
                changes += 1
                // AppKit may notify observers before completing its policy transition.
                // Bound recursion so the unfixed regression fails instead of crashing XCTest.
                if changes < 10 { preferences.showMenuBar = false }
                policy = newPolicy
            }, hasVisibleWindows: { false })
        preferences.showMenuBar = false
        XCTAssertEqual(changes, 1)
        XCTAssertEqual(defaults.writes, ["showMenuBar"])
        XCTAssertEqual(policy, .regular)
        preferences = nil
    }
}
