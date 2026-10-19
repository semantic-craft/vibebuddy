import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class SettingsS5Tests: XCTestCase {
    func testOldSummaryPanelOpensCombinedServices() {
        let name = "Sonori-S5-\(UUID())"
        let defaults = UserDefaults(suiteName: name)!
        defer { defaults.removePersistentDomain(forName: name) }
        defaults.set("summary", forKey: "settingsPanel")
        let preferences = ShellPreferences(defaults: defaults, currentActivationPolicy: { .accessory }, setActivationPolicy: { _ in }, hasVisibleWindows: { false })
        XCTAssertEqual(preferences.panel, .voices)
    }
}
