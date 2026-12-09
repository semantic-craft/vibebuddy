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
        XCTAssertEqual(about.appName, "VibeBuddy")
        XCTAssertEqual(about.version, "2.0.0")
        XCTAssertEqual(about.build, "75")
        XCTAssertFalse(about.tagline.isEmpty)
        XCTAssertFalse(about.copyright.isEmpty)
        XCTAssertEqual(about.minimumSystemVersion, "14.0+")
        XCTAssertEqual(about.licenseSpdx, "MIT")
        XCTAssertEqual(about.licenseText?.contains("MIT"), true)
        XCTAssertEqual(about.repoUrl, "https://github.com/semantic-craft/vibebuddy")
        XCTAssertEqual(about.releasesUrl, "https://github.com/semantic-craft/vibebuddy/releases")

        XCTAssertTrue(about.update.autoCheckEnabled)
        XCTAssertEqual(about.update.currentVersion, "2.0.0")
        XCTAssertEqual(about.update.currentBuild, "75")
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

        let appItem = try XCTUnwrap(menu.items.first(where: { $0.title == "VibeBuddy" }))
        let appMenu = try XCTUnwrap(appItem.submenu)

        let aboutItem = try XCTUnwrap(appMenu.items.first(where: { $0.identifier?.rawValue == "sonori.mainMenu.about" }))
        XCTAssertEqual(aboutItem.title, "关于 VibeBuddy")

        let checkItem = try XCTUnwrap(appMenu.items.first(where: { $0.identifier?.rawValue == "sonori.mainMenu.checkUpdates" }))
        XCTAssertEqual(checkItem.title, "检查更新…")
    }

    func testStatusContextMenuContainsAboutItem() throws {
        let controller = SuzuStatusController(installInSystemStatusBar: false) {}
        let menu = controller.buildContextMenu()

        let aboutItem = try XCTUnwrap(menu.items.first(where: { $0.identifier?.rawValue == "sonori.statusMenu.about" }))
        XCTAssertEqual(aboutItem.title, "关于 VibeBuddy…")
    }

    func testMinimumSystemVersionRendersWithoutDuplication() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--open-settings"]}"#)
        defer { bridge.shutdown() }

        let about = bridge.snapshot.settings.about
        XCTAssertEqual(about.minimumSystemVersion, "14.0+")
        XCTAssertFalse(about.minimumSystemVersion.contains("macOS"))
    }

    func testAppDelegateReconcileInvokesOnRequestTerminateOnceOnRelaunch() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test"]}"#)
        defer { bridge.shutdown() }

        let delegate = AppDelegate(bridge: bridge, installStatusItem: false, showWindowsOnScreen: false)
        var terminateCallCount = 0
        delegate.onRequestTerminate = {
            terminateCallCount += 1
        }

        let encoder = JSONEncoder()
        let data = try encoder.encode(bridge.snapshot)
        var dict = try JSONSerialization.jsonObject(with: data) as! [String: Any]
        dict["relaunchRequested"] = true
        let modifiedData = try JSONSerialization.data(withJSONObject: dict)
        let relaunchSnapshot = try JSONDecoder().decode(WorkbenchSnapshot.self, from: modifiedData)

        delegate.reconcile(with: relaunchSnapshot)
        XCTAssertEqual(terminateCallCount, 1)

        delegate.reconcile(with: relaunchSnapshot)
        XCTAssertEqual(terminateCallCount, 1)
    }

    func testInstallEligibilitySnapshotDecodesIneligibleReadOnlyVolume() throws {
        let json = #"{"status":"ineligibleReadOnlyVolume","installPath":"/Volumes/ReadOnly/Sonori.app"}"#
        let decoded = try JSONDecoder().decode(InstallEligibilitySnapshot.self, from: Data(json.utf8))
        XCTAssertEqual(decoded, .ineligibleReadOnlyVolume(installPath: "/Volumes/ReadOnly/Sonori.app"))
        XCTAssertEqual(decoded.statusLabel, "当前安装目录只读或无写入权限")
        XCTAssertTrue(decoded.allowsNetworkCheck)
        XCTAssertFalse(decoded.isInAppInstallEligible)
        XCTAssertTrue(decoded.detailExplanation.contains("只读宗卷"))

        let unknownJson = #"{"status":"futureUnknownStatus","installPath":"/foo"}"#
        XCTAssertThrowsError(try JSONDecoder().decode(InstallEligibilitySnapshot.self, from: Data(unknownJson.utf8)))
    }

    func testUpToDateTextUsesCurrentVersionInsteadOfOlderRemoteTag() {
        XCTAssertEqual(
            AboutSettingsView.upToDateText(currentVersion: "2.0.0", latestVersion: "0.19.2"),
            "VibeBuddy 已是最新版本 (2.0.0)"
        )
        XCTAssertEqual(
            AboutSettingsView.upToDateSummary(currentVersion: "2.0.0", latestVersion: "0.19.2"),
            "已是最新版本 2.0.0"
        )
        XCTAssertFalse(
            AboutSettingsView.upToDateText(currentVersion: "2.0.0", latestVersion: "0.19.2").contains("0.19.2")
        )
    }

    func testHookPortTextFormatsWithoutLocaleGroupingSeparator() {
        XCTAssertEqual(StatusSettingsPane.hookPortText(9876), "监听端口 127.0.0.1:9876")
        XCTAssertFalse(StatusSettingsPane.hookPortText(9876).contains(","))
    }
}
