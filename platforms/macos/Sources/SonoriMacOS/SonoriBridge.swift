import CSonoriHostAPI
import Darwin
import Foundation
import OSLog

public enum SonoriBridgeError: Error, Equatable, LocalizedError, Sendable {
    case abiVersionMismatch(expected: UInt32, actual: UInt32)
    case runtimeInitializationFailed
    case snapshotUnavailable
    case snapshotDecodeFailed(String)
    case intentDispatchFailed(Int32)
    case credentialValidationFailed
    case credentialActionFailed(Int32)

    public var errorDescription: String? {
        switch self {
        case .abiVersionMismatch(let expected, let actual):
            return "宿主 ABI 版本不匹配（期望 \(expected)，实际 \(actual)）"
        case .runtimeInitializationFailed:
            return "VibeBuddy 核心运行时初始化失败"
        case .snapshotUnavailable:
            return "无法读取运行时状态快照"
        case .snapshotDecodeFailed(let detail):
            return "状态快照解码失败：\(detail)"
        case .intentDispatchFailed(let status):
            return "操作下发失败（状态码 \(status)）"
        case .credentialValidationFailed:
            return "凭据校验失败：密钥不能为空或格式无效"
        case .credentialActionFailed(let status):
            return "凭据操作失败（状态码 \(status)）"
        }
    }
}

@MainActor
public final class SonoriBridge {
    private static let logger = Logger(subsystem: "com.vibebuddy.mac", category: "Bridge")
    private static let mobileSyncEnabledDefaultsKey = "vibebuddy.mobileSync.enabled"

    public private(set) var snapshot: WorkbenchSnapshot
    public let lineupStore: SurfaceStore<LineupWallSurfaceState>
    public let statusHeadlineStore: SurfaceStore<String>
    public let voiceDrawerStore: SurfaceStore<VoiceDrawerSurfaceState>
    public let settingsStore: SurfaceStore<ShellSettingsSurfaceState>
    public let onboardingStore: SurfaceStore<OnboardingSurfaceState>
    public let menuBarPanelStore: SurfaceStore<MenuBarPanelSurfaceState>
    public let bulletinStore: SurfaceStore<BulletinOverlaySnapshot>
    public let lastErrorStore: SurfaceStore<String?>
    public let mobileSyncStore: SurfaceStore<MobileSyncSurfaceState>
    public let mobilePublisher: CloudKitBroadcastPublisher
    public let loginItemStore: SurfaceStore<LoginItemSurfaceState>
    public let loginItemController: LoginItemController
    public private(set) var lastPolledRevision: UInt64 = 0
    public private(set) var snapshotDecodeCount: Int = 0

    private let resources: BridgeRuntimeResources
    private let decoder = JSONDecoder()
    private let encoder = JSONEncoder()
    private var snapshotObservers: [UUID: @MainActor @Sendable (WorkbenchSnapshot) -> Void] = [:]
    private var menuBarPanelObservers: [UUID: @MainActor @Sendable (MenuBarPanelSurfaceState) -> Void] = [:]

    public init(cliJson: String? = nil) throws {
        let actualVersion = sonori_host_api_version()
        guard actualVersion == UInt32(SONORI_HOST_API_VERSION) else {
            throw SonoriBridgeError.abiVersionMismatch(expected: UInt32(SONORI_HOST_API_VERSION), actual: actualVersion)
        }
        let ptr: OpaquePointer? = cliJson.map { $0.withCString { sonori_runtime_create_with_cli_json($0) } }
            ?? sonori_runtime_create_with_cli_json(nil)
        guard let validPtr = ptr else { throw SonoriBridgeError.runtimeInitializationFailed }
        self.resources = BridgeRuntimeResources(runtime: validPtr)
        let initial = try Self.fetchSnapshot(from: validPtr, decoder: decoder)
        self.snapshot = initial
        self.lineupStore = SurfaceStore(LineupWallSurfaceState(snapshot: initial))
        self.statusHeadlineStore = SurfaceStore(initial.menuBar.statusHeadline)
        self.voiceDrawerStore = SurfaceStore(VoiceDrawerSurfaceState(snapshot: initial))
        self.settingsStore = SurfaceStore(ShellSettingsSurfaceState(snapshot: initial))
        self.onboardingStore = SurfaceStore(OnboardingSurfaceState(snapshot: initial))
        self.menuBarPanelStore = SurfaceStore(MenuBarPanelSurfaceState(snapshot: initial))
        self.bulletinStore = SurfaceStore(initial.bulletin)
        self.lastErrorStore = SurfaceStore(nil)
        let isIsolatedSession = initial.settings.about.update.channel == .isolatedQa
            || Bundle.main.bundleIdentifier == "com.vibebuddy.mac.qa"
            || Bundle.main.bundleIdentifier == "com.sonori.agentvoice.qa"
        let initialSyncStore = SurfaceStore(MobileSyncSurfaceState(
            isEnabled: false,
            isAvailable: false,
            statusText: ""
        ))
        self.mobileSyncStore = initialSyncStore
        let publisher = CloudKitBroadcastPublisher(
            isIsolated: isIsolatedSession,
            onStatusChange: { status in
                Task { @MainActor in
                    var next = initialSyncStore.value
                    next.statusText = status
                    initialSyncStore.update(next)
                }
            }
        )
        self.mobilePublisher = publisher
        let persistedEnabled = !isIsolatedSession
            && (UserDefaults.standard.object(forKey: Self.mobileSyncEnabledDefaultsKey) as? Bool ?? true)
        initialSyncStore.update(MobileSyncSurfaceState(
            isEnabled: publisher.isAvailable && persistedEnabled,
            isAvailable: publisher.isAvailable,
            statusText: publisher.initialStatusText
        ))
        let initialLoginItemStore = SurfaceStore(LoginItemSurfaceState(
            state: .off,
            registrationAllowed: false
        ))
        self.loginItemStore = initialLoginItemStore
        let loginController = LoginItemController.live(
            isIsolated: isIsolatedSession,
            onStateChange: { nextState in
                initialLoginItemStore.update(nextState)
            }
        )
        self.loginItemController = loginController
        initialLoginItemStore.update(loginController.surfaceState)
        self.lastPolledRevision = initial.revision
        self.snapshotDecodeCount = 1
    }

    public func setLaunchAtLogin(_ enabled: Bool) {
        let controller = loginItemController
        Task { @MainActor [weak self] in
            _ = await controller.setEnabled(enabled)
            guard let self else { return }
            self.send(.setLaunchAtLogin(self.loginItemStore.value.state == .enabled))
        }
    }

    public func refreshLoginItemState() {
        loginItemController.refresh()
        let isEnabled = loginItemStore.value.state == .enabled
        if snapshot.settings.general.launchAtLogin != isEnabled {
            send(.setLaunchAtLogin(isEnabled))
        }
    }

    public func setMobileSyncEnabled(_ enabled: Bool) {
        let effective = mobilePublisher.isAvailable && enabled
        if mobilePublisher.isAvailable {
            UserDefaults.standard.set(enabled, forKey: Self.mobileSyncEnabledDefaultsKey)
        }
        var next = mobileSyncStore.value
        next.isEnabled = effective
        next.statusText = effective ? mobilePublisher.initialStatusText : (mobilePublisher.isAvailable ? "已暂停同步至 iPhone" : mobilePublisher.initialStatusText)
        mobileSyncStore.update(next)
    }

    public func drainMobileBroadcasts() -> [MobileBroadcastEvent] {
        guard let rt = resources.getRuntime(),
              let rawPtr = sonori_runtime_drain_mobile_broadcasts_json(rt)
        else {
            return []
        }
        defer { sonori_string_free(rawPtr) }
        let data = Data(bytes: rawPtr, count: strlen(rawPtr))
        return (try? decoder.decode([MobileBroadcastEvent].self, from: data)) ?? []
    }

    public func drainAndPublishMobileBroadcastsIfEnabled() {
        guard mobileSyncStore.value.isEnabled, mobilePublisher.isAvailable else { return }
        let events = drainMobileBroadcasts()
        if !events.isEmpty {
            mobilePublisher.publish(events)
        }
    }

    public func shutdown() {
        resources.shutdown()
    }

    public func clearError() {
        lastErrorStore.update(nil)
    }

    @discardableResult
    public func observeSnapshots(
        emitInitial: Bool = false,
        _ observer: @escaping @MainActor @Sendable (WorkbenchSnapshot) -> Void
    ) -> BridgeObserverToken {
        let id = UUID()
        snapshotObservers[id] = observer
        if emitInitial {
            observer(snapshot)
        }
        return BridgeObserverToken { [weak self] in
            Task { @MainActor [weak self] in
                self?.snapshotObservers.removeValue(forKey: id)
            }
        }
    }

    @discardableResult
    public func observeMenuBarPanel(
        _ observer: @escaping @MainActor @Sendable (MenuBarPanelSurfaceState) -> Void
    ) -> BridgeObserverToken {
        let id = UUID()
        menuBarPanelObservers[id] = observer
        return BridgeObserverToken { [weak self] in
            Task { @MainActor [weak self] in
                self?.menuBarPanelObservers.removeValue(forKey: id)
            }
        }
    }

    public func versionSnapshotJson() -> String {
        let sortedEncoder = JSONEncoder()
        sortedEncoder.outputFormatting = [.sortedKeys]
        if let data = try? sortedEncoder.encode(snapshot) {
            return String(decoding: data, as: UTF8.self)
        }
        return #"{"apiVersion":1}"#
    }

    public func startPolling(interval: TimeInterval = 0.05) {
        stopPolling()
        guard let rt = resources.getRuntime() else { return }
        let rawFd = sonori_runtime_wakeup_fd(rt)
        if rawFd >= 0 {
            let dupFd = Darwin.fcntl(rawFd, F_DUPFD_CLOEXEC, 0)
            if dupFd >= 0 {
                let source = DispatchSource.makeReadSource(fileDescriptor: dupFd, queue: .main)
                source.setEventHandler { [weak self] in
                    guard let self, self.resources.getRuntime() != nil else {
                        var buf = [UInt8](repeating: 0, count: 64)
                        while Darwin.read(dupFd, &buf, buf.count) > 0 {}
                        return
                    }
                    self.pollAndRecordError()
                }
                source.setCancelHandler {
                    Darwin.close(dupFd)
                }
                resources.setPolling(wakeup: source, fallback: nil)
                source.resume()
                return
            }
        }
        let timer = DispatchSource.makeTimerSource(queue: .main)
        let leewayMs = max(10, Int(interval * 500))
        timer.schedule(deadline: .now() + interval, repeating: interval, leeway: .milliseconds(leewayMs))
        timer.setEventHandler { [weak self] in
            self?.pollAndRecordError()
        }
        resources.setPolling(wakeup: nil, fallback: timer)
        timer.resume()
    }

    public func stopPolling() {
        resources.stopPolling()
    }

    @discardableResult
    public func pollOnce(force: Bool = false) throws -> Bool {
        guard let rt = resources.getRuntime() else { return false }
        if !force {
            let rev = sonori_runtime_poll_revision(rt)
            guard rev != lastPolledRevision else { return false }
        }
        let patch = try Self.fetchSurfacePatch(from: rt, sinceRevision: lastPolledRevision, decoder: decoder)
        lastPolledRevision = patch.revision
        snapshotDecodeCount += 1
        applyPatch(patch)
        return true
    }

    public func dispatch(_ intent: HostIntent) throws {
        guard let rt = resources.getRuntime() else { throw SonoriBridgeError.runtimeInitializationFailed }
        let data = try encoder.encode(intent)
        let json = String(decoding: data, as: UTF8.self)
        let status = json.withCString { sonori_runtime_dispatch_intent_json(rt, $0) }
        guard status == SONORI_STATUS_OK else { throw SonoriBridgeError.intentDispatchFailed(status) }
        _ = try pollOnce(force: true)
    }

    public func send(_ intent: HostIntent) {
        do {
            try dispatch(intent)
            lastErrorStore.update(nil)
        } catch {
            recordError(error, context: "Intent dispatch")
        }
    }

    public func dispatchCredentialAction(_ action: HostCredentialAction) throws {
        guard let rt = resources.getRuntime() else { throw SonoriBridgeError.runtimeInitializationFailed }
        let data = try encoder.encode(action)
        let json = String(decoding: data, as: UTF8.self)
        let status = json.withCString { sonori_runtime_credential_action_json(rt, $0) }
        if status == SONORI_STATUS_ERR_VALIDATION {
            throw SonoriBridgeError.credentialValidationFailed
        }
        guard status == SONORI_STATUS_OK else { throw SonoriBridgeError.credentialActionFailed(status) }
        _ = try pollOnce(force: true)
    }

    private func pollAndRecordError() {
        do {
            _ = try pollOnce()
        } catch {
            recordError(error, context: "Snapshot poll")
        }
    }

    private func recordError(_ error: Error, context: String) {
        let message = (error as? LocalizedError)?.errorDescription ?? String(describing: error)
        Self.logger.error("\(context, privacy: .public) failed: \(message, privacy: .public)")
        lastErrorStore.update(message)
    }

    private func applyPatch(_ patch: WorkbenchSurfacePatch) {
        snapshot.apiVersion = patch.apiVersion
        snapshot.revision = patch.revision
        if let shell = patch.shell {
            snapshot.activationPolicy = shell.activationPolicy
            snapshot.visibleWindows = shell.visibleWindows
            snapshot.keyWindow = shell.keyWindow
            snapshot.relaunchRequested = shell.relaunchRequested
        }
        if var mb = patch.menuBar {
            if mb.personaChips == nil {
                mb.personaChips = snapshot.menuBar.personaChips
            }
            snapshot.menuBar = mb
        }
        if let np = patch.nowPlaying { snapshot.nowPlaying = np }
        if let rd = patch.recentDeliveries { snapshot.recentDeliveries = rd }
        if let cap = patch.capsule { snapshot.capsule = cap }
        if let bul = patch.bulletin { snapshot.bulletin = bul }
        if let lw = patch.lineupWall { snapshot.lineupWall = lw }
        let prevDrawerOpen = snapshot.voiceDrawer.isOpen
        let prevDrawerTarget = snapshot.voiceDrawer.targetSpeaker
        if let vd = patch.voiceDrawer { snapshot.voiceDrawer = vd }
        let drawerOpenChanged = snapshot.voiceDrawer.isOpen != prevDrawerOpen
        let drawerTargetChanged = snapshot.voiceDrawer.targetSpeaker != prevDrawerTarget
        if var nextSettings = patch.settings {
            if nextSettings.about.licenseText == nil {
                nextSettings.about.licenseText = snapshot.settings.about.licenseText
            }
            snapshot.settings = nextSettings
        }
        if let ob = patch.onboarding { snapshot.onboarding = ob }

        if let mb = patch.menuBar {
            statusHeadlineStore.update(mb.statusHeadline)
        }
        if patch.menuBar != nil || patch.nowPlaying != nil || patch.recentDeliveries != nil {
            let nextMenuState = MenuBarPanelSurfaceState(snapshot: snapshot)
            let changed = menuBarPanelStore.value != nextMenuState
            menuBarPanelStore.update(nextMenuState)
            if changed {
                for observer in menuBarPanelObservers.values {
                    observer(nextMenuState)
                }
            }
        }
        if let bul = patch.bulletin {
            bulletinStore.update(bul)
        }
        if patch.lineupWall != nil || drawerOpenChanged {
            lineupStore.update(LineupWallSurfaceState(snapshot: snapshot))
        }
        if patch.voiceDrawer != nil || (patch.recentDeliveries != nil && snapshot.voiceDrawer.isOpen) {
            voiceDrawerStore.update(VoiceDrawerSurfaceState(snapshot: snapshot))
        }
        if patch.settings != nil || drawerOpenChanged || drawerTargetChanged {
            settingsStore.update(ShellSettingsSurfaceState(snapshot: snapshot))
        }
        if patch.onboarding != nil
            || patch.voiceDrawer != nil
            || (snapshot.visibleWindows.contains(.onboarding) && (patch.nowPlaying != nil || patch.recentDeliveries != nil)) {
            onboardingStore.update(OnboardingSurfaceState(snapshot: snapshot))
        }
        for observer in snapshotObservers.values {
            observer(snapshot)
        }
    }

    private static func fetchSnapshot(from rt: OpaquePointer, decoder: JSONDecoder) throws -> WorkbenchSnapshot {
        guard let rawPtr = sonori_runtime_snapshot_json(rt) else { throw SonoriBridgeError.snapshotUnavailable }
        defer { sonori_string_free(rawPtr) }
        let data = Data(bytes: rawPtr, count: strlen(rawPtr))
        do { return try decoder.decode(WorkbenchSnapshot.self, from: data) }
        catch { throw SonoriBridgeError.snapshotDecodeFailed(String(describing: error)) }
    }

    private static func fetchSurfacePatch(
        from rt: OpaquePointer,
        sinceRevision: UInt64,
        decoder: JSONDecoder
    ) throws -> WorkbenchSurfacePatch {
        guard let rawPtr = sonori_runtime_poll_surface_patch_json(rt, sinceRevision) else {
            throw SonoriBridgeError.snapshotUnavailable
        }
        defer { sonori_string_free(rawPtr) }
        let data = Data(bytes: rawPtr, count: strlen(rawPtr))
        do { return try decoder.decode(WorkbenchSurfacePatch.self, from: data) }
        catch { throw SonoriBridgeError.snapshotDecodeFailed(String(describing: error)) }
    }
}
