import AppKit
import SwiftUI
import XCTest
@testable import SonoriMacOS

@MainActor
final class AboutAndUpdateTests: XCTestCase {
    func testAboutSettingsTabSelectionAndSnapshotContent() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--open-settings"]}"#)
        defer { bridge.shutdown() }

        bridge.send(.selectSettingsTab(.about))
        let settings = ShellSettingsViewModel(snapshot: bridge.snapshot.settings)
        XCTAssertEqual(settings.activeTab, .about)

        let about = settings.about
        XCTAssertEqual(about.appName, "Sonori")
        XCTAssertEqual(about.version, "0.18.0")
        XCTAssertEqual(about.build, "37")
        XCTAssertFalse(about.tagline.isEmpty)
        XCTAssertFalse(about.copyright.isEmpty)
        XCTAssertFalse(about.minimumSystemVersion.isEmpty)
        XCTAssertEqual(about.licenseSpdx, "MIT")
        XCTAssertTrue(about.licenseText.contains("MIT"))
        XCTAssertEqual(about.repoUrl, "https://github.com/semantic-craft/sonori")
        XCTAssertEqual(about.releasesUrl, "https://github.com/semantic-craft/sonori/releases")

        XCTAssertTrue(about.update.autoCheckEnabled)
        XCTAssertEqual(about.update.currentVersion, "0.18.0")
        XCTAssertEqual(about.update.currentBuild, "37")
    }

    func testAutoCheckUpdatesToggleIntentRoundtrip() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--open-settings"]}"#)
        defer { bridge.shutdown() }

        XCTAssertTrue(bridge.snapshot.settings.about.update.autoCheckEnabled)

        bridge.send(.setAutoCheckUpdates(false))
        XCTAssertFalse(bridge.snapshot.settings.about.update.autoCheckEnabled)

        bridge.send(.setAutoCheckUpdates(true))
        XCTAssertTrue(bridge.snapshot.settings.about.update.autoCheckEnabled)
    }

    func testCheckForUpdatesAndDismissErrorRoundtrip() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--open-settings"]}"#)
        defer { bridge.shutdown() }

        bridge.send(.checkForUpdates)
        // In isolated QA smoke test, network is not reached
        bridge.send(.dismissUpdateError)

        let view = AboutSettingsView(bridge: bridge)
        XCTAssertNotNil(view)
    }

    func testMainMenuContainsAboutAndCheckForUpdatesItems() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test"]}"#)
        defer { bridge.shutdown() }

        let delegate = AppDelegate(bridge: bridge, installStatusItem: false, showWindowsOnScreen: false)
        let menu = delegate.installMainMenu()

        let appItem = try XCTUnwrap(menu.items.first(where: { $0.title == "Sonori" }))
        let appMenu = try XCTUnwrap(appItem.submenu)

        let aboutItem = try XCTUnwrap(appMenu.items.first(where: { $0.identifier?.rawValue == "sonori.mainMenu.about" }))
        XCTAssertEqual(aboutItem.title, "关于 Sonori")

        let checkItem = try XCTUnwrap(appMenu.items.first(where: { $0.identifier?.rawValue == "sonori.mainMenu.checkUpdates" }))
        XCTAssertEqual(checkItem.title, "检查更新…")
    }

    func testStatusContextMenuContainsAboutItem() throws {
        let controller = SuzuStatusController(installInSystemStatusBar: false) {}
        let menu = controller.buildContextMenu()

        let aboutItem = try XCTUnwrap(menu.items.first(where: { $0.identifier?.rawValue == "sonori.statusMenu.about" }))
        XCTAssertEqual(aboutItem.title, "关于 Sonori…")
    }
}
