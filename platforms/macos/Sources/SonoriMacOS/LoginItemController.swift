import Foundation
import ServiceManagement

public enum LoginItemState: String, Equatable, Sendable {
    case off, enabled, needsApproval, unavailable

    public var label: String {
        switch self {
        case .off: "登录时不启动"
        case .enabled: "已启用登录时启动"
        case .needsApproval: "等待你在系统设置中批准"
        case .unavailable: "系统尚未识别此 App"
        }
    }
}

public struct LoginItemSurfaceState: Equatable, Sendable {
    public var state: LoginItemState
    public var registrationAllowed: Bool
    public var busy: Bool
    public var message: String

    public init(
        state: LoginItemState,
        registrationAllowed: Bool,
        busy: Bool = false,
        message: String = ""
    ) {
        self.state = state
        self.registrationAllowed = registrationAllowed
        self.busy = busy
        self.message = message
    }
}

@MainActor
public protocol LoginItemService {
    var state: LoginItemState { get }
    func setEnabled(_ enabled: Bool) async throws
    func openSettings()
}

@MainActor
public struct SystemLoginItemService: LoginItemService {
    public init() {}

    public var state: LoginItemState {
        switch SMAppService.mainApp.status {
        case .enabled: .enabled
        case .requiresApproval: .needsApproval
        case .notRegistered: .off
        case .notFound: .unavailable
        @unknown default: .unavailable
        }
    }

    public func setEnabled(_ enabled: Bool) async throws {
        if enabled {
            try SMAppService.mainApp.register()
        } else {
            try await SMAppService.mainApp.unregister()
        }
    }

    public func openSettings() {
        SMAppService.openSystemSettingsLoginItems()
    }
}

@MainActor
public struct PreviewLoginItemService: LoginItemService {
    public init() {}

    public var state: LoginItemState { .off }
    public func setEnabled(_ enabled: Bool) async throws {}
    public func openSettings() {}
}

@MainActor
public final class LoginItemController {
    public private(set) var surfaceState: LoginItemSurfaceState
    private let service: any LoginItemService
    private let onStateChange: @MainActor (LoginItemSurfaceState) -> Void

    public init(
        service: any LoginItemService,
        registrationAllowed: Bool,
        onStateChange: @escaping @MainActor (LoginItemSurfaceState) -> Void = { _ in }
    ) {
        self.service = service
        self.onStateChange = onStateChange
        let initialState = service.state
        self.surfaceState = LoginItemSurfaceState(
            state: initialState,
            registrationAllowed: registrationAllowed,
            busy: false,
            message: initialState == .needsApproval ? initialState.label : ""
        )
    }

    public static func isStandardApplicationsBundle(
        _ bundleURL: URL,
        homeDirectory: URL = FileManager.default.homeDirectoryForCurrentUser
    ) -> Bool {
        let bundle = bundleURL.resolvingSymlinksInPath().standardizedFileURL
        guard bundle.pathExtension == "app" else { return false }
        let parentPath = bundle.deletingLastPathComponent().standardizedFileURL.path
        let allowedRoots = [
            URL(fileURLWithPath: "/Applications", isDirectory: true).resolvingSymlinksInPath().standardizedFileURL.path,
            homeDirectory.appendingPathComponent("Applications", isDirectory: true).resolvingSymlinksInPath().standardizedFileURL.path,
        ]
        return allowedRoots.contains(parentPath)
    }

    public static func live(
        isIsolated: Bool,
        bundleURL: URL = Bundle.main.bundleURL,
        homeDirectory: URL = FileManager.default.homeDirectoryForCurrentUser,
        onStateChange: @escaping @MainActor (LoginItemSurfaceState) -> Void = { _ in }
    ) -> LoginItemController {
        let allowed = !isIsolated && isStandardApplicationsBundle(bundleURL, homeDirectory: homeDirectory)
        let service: any LoginItemService = allowed ? SystemLoginItemService() : PreviewLoginItemService()
        return LoginItemController(
            service: service,
            registrationAllowed: allowed,
            onStateChange: onStateChange
        )
    }

    public func refresh() {
        let observed = service.state
        let nextMessage = observed == .needsApproval ? observed.label : ""
        publish(LoginItemSurfaceState(
            state: observed,
            registrationAllowed: surfaceState.registrationAllowed,
            busy: surfaceState.busy,
            message: nextMessage
        ))
    }

    @discardableResult
    public func setEnabled(_ enabled: Bool) async -> Bool {
        guard !surfaceState.busy else { return false }
        guard !enabled || surfaceState.registrationAllowed else {
            publish(LoginItemSurfaceState(
                state: surfaceState.state,
                registrationAllowed: surfaceState.registrationAllowed,
                busy: false,
                message: "请先把 VibeBuddy 安装到 Applications 目录，再开启登录时启动。"
            ))
            return false
        }

        publish(LoginItemSurfaceState(
            state: surfaceState.state,
            registrationAllowed: surfaceState.registrationAllowed,
            busy: true,
            message: surfaceState.message
        ))

        do {
            try await service.setEnabled(enabled)
            // Always read back OS status; requiresApproval must never be reported as enabled.
            let observed = service.state
            publish(LoginItemSurfaceState(
                state: observed,
                registrationAllowed: surfaceState.registrationAllowed,
                busy: false,
                message: observed == .needsApproval ? observed.label : ""
            ))
            return enabled ? observed == .enabled : observed == .off
        } catch {
            let observed = service.state
            publish(LoginItemSurfaceState(
                state: observed,
                registrationAllowed: surfaceState.registrationAllowed,
                busy: false,
                message: "登录项未完成变更，请在系统设置中检查。"
            ))
            return false
        }
    }

    public func openSettings() {
        service.openSettings()
    }

    private func publish(_ next: LoginItemSurfaceState) {
        guard surfaceState != next else { return }
        surfaceState = next
        onStateChange(next)
    }
}
