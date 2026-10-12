import AppKit
import Combine
import ServiceManagement

// Read back the OS state after every request; approval pending is not enabled.
enum LoginItemState: Equatable {
    case off, enabled, needsApproval, unavailable
    var label: String {
        switch self {
        case .off: "登录时不启动"
        case .enabled: "已启用登录时启动"
        case .needsApproval: "等待你在系统设置中批准"
        case .unavailable: "系统尚未识别此 App"
        }
    }
}
@MainActor protocol LoginItemService {
    var state: LoginItemState { get }
    func setEnabled(_ enabled: Bool) async throws
    func openSettings()
}
@MainActor struct SystemLoginItemService: LoginItemService {
    var state: LoginItemState {
        switch SMAppService.mainApp.status {
        case .enabled: .enabled
        case .requiresApproval: .needsApproval
        case .notRegistered: .off
        case .notFound: .unavailable
        @unknown default: .unavailable
        }
    }
    func setEnabled(_ enabled: Bool) async throws {
        if enabled { try SMAppService.mainApp.register() }
        else { try await SMAppService.mainApp.unregister() }
    }
    func openSettings() { SMAppService.openSystemSettingsLoginItems() }
}
@MainActor final class LoginItemController: ObservableObject {
    @Published private(set) var state: LoginItemState
    @Published private(set) var busy = false
    @Published private(set) var message = ""
    let registrationAllowed: Bool
    private let service: any LoginItemService
    init(service: any LoginItemService, registrationAllowed: Bool) {
        self.service = service; self.registrationAllowed = registrationAllowed; state = service.state
    }
    static func live() -> LoginItemController {
        let bundle = Bundle.main.bundleURL.standardizedFileURL
        let roots = [URL(fileURLWithPath: "/Applications"), FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Applications")]
        let installed = bundle.pathExtension == "app" && roots.contains { bundle.deletingLastPathComponent() == $0 }
        if ProcessInfo.processInfo.arguments.contains("--ui-smoke-test") {
            return LoginItemController(service: PreviewLoginItemService(), registrationAllowed: false)
        }
        return LoginItemController(service: SystemLoginItemService(), registrationAllowed: installed)
    }
    func refresh() { state = service.state; message = "" }
    @discardableResult func setEnabled(_ enabled: Bool) async -> Bool {
        guard !busy else { return false }
        guard !enabled || registrationAllowed else { message = "请先把 Sonori 移入 Applications，再开启登录时启动。"; return false }
        busy = true; defer { busy = false }
        do {
            try await service.setEnabled(enabled); refresh(); message = state.label
            return enabled ? state == .enabled : state == .off
        } catch {
            refresh(); message = "登录项未完成变更，请在系统设置中检查。"; return false
        }
    }
    func openSettings() { service.openSettings() }
    func prepareForRemoval() async -> Bool {
        refresh()
        if state == .off { return true }
        return await setEnabled(false)
    }
}
@MainActor private struct PreviewLoginItemService: LoginItemService {
    var state: LoginItemState { .off }
    func setEnabled(_ enabled: Bool) async throws {}
    func openSettings() {}
}
