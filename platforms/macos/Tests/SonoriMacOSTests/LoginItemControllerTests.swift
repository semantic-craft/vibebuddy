import Foundation
import XCTest
@testable import SonoriMacOS

@MainActor
private final class MockLoginItemService: LoginItemService {
    struct MockError: Error {}

    var state: LoginItemState
    var nextStateOnEnable: LoginItemState = .enabled
    var nextStateOnDisable: LoginItemState = .off
    var shouldThrow = false
    var setEnabledCalls: [Bool] = []
    var openSettingsCallCount = 0

    init(initialState: LoginItemState = .off) {
        self.state = initialState
    }

    func setEnabled(_ enabled: Bool) async throws {
        setEnabledCalls.append(enabled)
        if shouldThrow {
            throw MockError()
        }
        state = enabled ? nextStateOnEnable : nextStateOnDisable
    }

    func openSettings() {
        openSettingsCallCount += 1
    }
}

@MainActor
final class LoginItemControllerTests: XCTestCase {
    func testEnableAndDisableRoundtripUpdatesStateAndNotifiesObserver() async {
        let mock = MockLoginItemService(initialState: .off)
        var observedStates: [LoginItemSurfaceState] = []
        let controller = LoginItemController(
            service: mock,
            registrationAllowed: true,
            onStateChange: { observedStates.append($0) }
        )

        XCTAssertEqual(controller.surfaceState.state, .off)
        XCTAssertFalse(controller.surfaceState.busy)

        let enabled = await controller.setEnabled(true)
        XCTAssertTrue(enabled)
        XCTAssertEqual(mock.setEnabledCalls, [true])
        XCTAssertEqual(controller.surfaceState.state, .enabled)
        XCTAssertEqual(controller.surfaceState.message, "")
        XCTAssertFalse(controller.surfaceState.busy)

        let disabled = await controller.setEnabled(false)
        XCTAssertTrue(disabled)
        XCTAssertEqual(mock.setEnabledCalls, [true, false])
        XCTAssertEqual(controller.surfaceState.state, .off)
        XCTAssertEqual(controller.surfaceState.message, "")
        XCTAssertFalse(controller.surfaceState.busy)
        XCTAssertFalse(observedStates.isEmpty)
    }

    func testNeedsApprovalIsNeverFakedAsEnabledAndClearsAfterUserApproves() async {
        let mock = MockLoginItemService(initialState: .off)
        mock.nextStateOnEnable = .needsApproval
        let controller = LoginItemController(service: mock, registrationAllowed: true)

        let result = await controller.setEnabled(true)
        XCTAssertFalse(result)
        XCTAssertEqual(controller.surfaceState.state, .needsApproval)
        XCTAssertNotEqual(controller.surfaceState.state, .enabled)
        XCTAssertEqual(controller.surfaceState.message, LoginItemState.needsApproval.label)

        controller.refresh()
        XCTAssertEqual(controller.surfaceState.state, .needsApproval)
        XCTAssertEqual(controller.surfaceState.message, LoginItemState.needsApproval.label)

        controller.openSettings()
        XCTAssertEqual(mock.openSettingsCallCount, 1)

        mock.state = .enabled
        controller.refresh()
        XCTAssertEqual(controller.surfaceState.state, .enabled)
        XCTAssertEqual(controller.surfaceState.message, "")
    }

    func testUninstalledBundleGuardBlocksEnableWithoutCallingService() async {
        let mock = MockLoginItemService(initialState: .off)
        let controller = LoginItemController(service: mock, registrationAllowed: false)

        let result = await controller.setEnabled(true)
        XCTAssertFalse(result)
        XCTAssertTrue(mock.setEnabledCalls.isEmpty)
        XCTAssertEqual(controller.surfaceState.state, .off)
        XCTAssertEqual(
            controller.surfaceState.message,
            "请先把 VibeBuddy 安装到 Applications 目录，再开启登录时启动。"
        )
    }

    func testStandardApplicationsBundleAndIsolatedLiveGuard() async {
        let fakeHome = URL(fileURLWithPath: "/Users/tester", isDirectory: true)
        XCTAssertTrue(LoginItemController.isStandardApplicationsBundle(
            URL(fileURLWithPath: "/Applications/VibeBuddy.app"),
            homeDirectory: fakeHome
        ))
        XCTAssertTrue(LoginItemController.isStandardApplicationsBundle(
            URL(fileURLWithPath: "/Users/tester/Applications/VibeBuddy.app"),
            homeDirectory: fakeHome
        ))
        XCTAssertFalse(LoginItemController.isStandardApplicationsBundle(
            URL(fileURLWithPath: "/tmp/VibeBuddy.app"),
            homeDirectory: fakeHome
        ))
        XCTAssertFalse(LoginItemController.isStandardApplicationsBundle(
            URL(fileURLWithPath: "/Applications/VibeBuddy"),
            homeDirectory: fakeHome
        ))

        let isolated = LoginItemController.live(
            isIsolated: true,
            bundleURL: URL(fileURLWithPath: "/Applications/VibeBuddy.app"),
            homeDirectory: fakeHome
        )
        XCTAssertFalse(isolated.surfaceState.registrationAllowed)
        XCTAssertEqual(isolated.surfaceState.state, .off)
        let isolatedEnable = await isolated.setEnabled(true)
        XCTAssertFalse(isolatedEnable)

        let devBuild = LoginItemController.live(
            isIsolated: false,
            bundleURL: URL(fileURLWithPath: "/Volumes/Data/Projects/vibebuddy/dist/VibeBuddy.app"),
            homeDirectory: fakeHome
        )
        XCTAssertFalse(devBuild.surfaceState.registrationAllowed)
        XCTAssertEqual(devBuild.surfaceState.state, .off)
    }

    func testServiceErrorClearsBusyAndSurfacesFailureMessage() async {
        let mock = MockLoginItemService(initialState: .off)
        mock.shouldThrow = true
        let controller = LoginItemController(service: mock, registrationAllowed: true)

        let result = await controller.setEnabled(true)
        XCTAssertFalse(result)
        XCTAssertFalse(controller.surfaceState.busy)
        XCTAssertEqual(controller.surfaceState.state, .off)
        XCTAssertEqual(controller.surfaceState.message, "登录项未完成变更，请在系统设置中检查。")
    }

    func testStandardApplicationsBundleResolvesSymlinkedApplicationsDir() throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("vibebuddy-login-item-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: root) }

        let realApps = root.appendingPathComponent("RealApps", isDirectory: true)
        let appBundle = realApps.appendingPathComponent("VibeBuddy.app", isDirectory: true)
        let fakeHome = root.appendingPathComponent("Home", isDirectory: true)
        let linkedApps = fakeHome.appendingPathComponent("Applications", isDirectory: true)
        try fm.createDirectory(at: appBundle, withIntermediateDirectories: true)
        try fm.createDirectory(at: fakeHome, withIntermediateDirectories: true)
        try fm.createSymbolicLink(at: linkedApps, withDestinationURL: realApps)

        XCTAssertTrue(LoginItemController.isStandardApplicationsBundle(
            appBundle,
            homeDirectory: fakeHome
        ))
        XCTAssertTrue(LoginItemController.isStandardApplicationsBundle(
            linkedApps.appendingPathComponent("VibeBuddy.app", isDirectory: true),
            homeDirectory: fakeHome
        ))
    }

    func testBridgeRefreshLoginItemStateSyncsSnapshotPreference() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test"]}"#)
        defer { bridge.shutdown() }

        bridge.send(.setLaunchAtLogin(true))
        XCTAssertTrue(bridge.snapshot.settings.general.launchAtLogin)

        bridge.refreshLoginItemState()
        XCTAssertEqual(bridge.loginItemStore.value.state, .off)
        XCTAssertFalse(bridge.snapshot.settings.general.launchAtLogin)
    }
}
