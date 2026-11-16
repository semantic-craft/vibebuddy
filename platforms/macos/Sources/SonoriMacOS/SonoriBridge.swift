import Combine
import CSonoriHostAPI
import Darwin
import Foundation

public enum SonoriBridgeError: Error, Equatable {
    case abiVersionMismatch(expected: UInt32, actual: UInt32)
    case runtimeInitializationFailed
    case snapshotUnavailable
    case snapshotDecodeFailed(String)
    case intentDispatchFailed(Int32)
    case credentialActionFailed(Int32)
}

@MainActor
public final class SurfaceStore<Value: Equatable>: ObservableObject {
    @Published public private(set) var value: Value
    public private(set) var emissionCount: Int = 0

    public init(_ initialValue: Value) {
        self.value = initialValue
    }

    public func update(_ next: Value) {
        guard value != next else { return }
        value = next
        emissionCount += 1
    }
}

public struct LineupWallSurfaceState: Equatable, Sendable {
    public let lineupWall: LineupWallSnapshot
    public let isDrawerOpen: Bool

    public init(lineupWall: LineupWallSnapshot, isDrawerOpen: Bool) {
        self.lineupWall = lineupWall
        self.isDrawerOpen = isDrawerOpen
    }

    public init(snapshot: WorkbenchSnapshot) {
        self.lineupWall = snapshot.lineupWall
        self.isDrawerOpen = snapshot.voiceDrawer.isOpen
    }
}

public struct VoiceDrawerSurfaceState: Equatable, Sendable {
    public let voiceDrawer: VoiceDrawerSnapshot
    public let recentDeliveries: [RecentDeliverySnapshot]

    public init(voiceDrawer: VoiceDrawerSnapshot, recentDeliveries: [RecentDeliverySnapshot]) {
        self.voiceDrawer = voiceDrawer
        self.recentDeliveries = recentDeliveries
    }

    public init(snapshot: WorkbenchSnapshot) {
        self.voiceDrawer = snapshot.voiceDrawer
        let targetSource = snapshot.voiceDrawer.targetSpeaker?.source ?? "codex"
        self.recentDeliveries = snapshot.recentDeliveries.filter { $0.speaker.source == targetSource }
    }
}

public struct ShellSettingsSurfaceState: Equatable, Sendable {
    public let settings: ShellSettingsSnapshot
    public let isVoiceDrawerOpen: Bool

    public init(settings: ShellSettingsSnapshot, isVoiceDrawerOpen: Bool) {
        self.settings = settings
        self.isVoiceDrawerOpen = isVoiceDrawerOpen
    }

    public init(snapshot: WorkbenchSnapshot) {
        self.settings = snapshot.settings
        self.isVoiceDrawerOpen = snapshot.voiceDrawer.isOpen
    }
}

public struct OnboardingSurfaceState: Equatable, Sendable {
    public let model: OnboardingViewModel
    public let voiceItems: [VoiceCatalogItemSnapshot]

    public init(model: OnboardingViewModel, voiceItems: [VoiceCatalogItemSnapshot]) {
        self.model = model
        self.voiceItems = voiceItems
    }

    public init(snapshot: WorkbenchSnapshot) {
        self.model = OnboardingViewModel(workbench: snapshot)
        self.voiceItems = snapshot.voiceDrawer.voicePicker.items
    }
}

public struct MenuBarPanelSurfaceState: Equatable, Sendable {
    public let menuBar: MenuBarSnapshot
    public let nowPlaying: NowPlayingSnapshot
    public let recentDeliveries: [RecentDeliverySnapshot]

    public init(
        menuBar: MenuBarSnapshot,
        nowPlaying: NowPlayingSnapshot,
        recentDeliveries: [RecentDeliverySnapshot]
    ) {
        self.menuBar = menuBar
        self.nowPlaying = nowPlaying
        self.recentDeliveries = recentDeliveries
    }

    public init(snapshot: WorkbenchSnapshot) {
        self.menuBar = snapshot.menuBar
        self.nowPlaying = snapshot.nowPlaying
        self.recentDeliveries = snapshot.recentDeliveries
    }
}

@MainActor
public final class SonoriBridge {
    public private(set) var snapshot: WorkbenchSnapshot
    private let snapshotSubject: CurrentValueSubject<WorkbenchSnapshot, Never>
    public var snapshotPublisher: AnyPublisher<WorkbenchSnapshot, Never> { snapshotSubject.eraseToAnyPublisher() }
    public let lineupStore: SurfaceStore<LineupWallSurfaceState>
    public let statusHeadlineStore: SurfaceStore<String>
    public let voiceDrawerStore: SurfaceStore<VoiceDrawerSurfaceState>
    public let settingsStore: SurfaceStore<ShellSettingsSurfaceState>
    public let onboardingStore: SurfaceStore<OnboardingSurfaceState>
    public let menuBarPanelStore: SurfaceStore<MenuBarPanelSurfaceState>
    public let bulletinStore: SurfaceStore<BulletinOverlaySnapshot>
    public private(set) var lastPolledRevision: UInt64 = 0
    public private(set) var snapshotDecodeCount: Int = 0

    private var runtime: OpaquePointer?
    private var wakeupSource: DispatchSourceRead?
    private var fallbackTimer: Timer?
    private let decoder = JSONDecoder()

    public init(cliJson: String? = nil) throws {
        let actualVersion = sonori_host_api_version()
        guard actualVersion == UInt32(SONORI_HOST_API_VERSION) else {
            throw SonoriBridgeError.abiVersionMismatch(expected: UInt32(SONORI_HOST_API_VERSION), actual: actualVersion)
        }
        let ptr: OpaquePointer? = cliJson.map { $0.withCString { sonori_runtime_create_with_cli_json($0) } }
            ?? sonori_runtime_create_with_cli_json(nil)
        guard let validPtr = ptr else { throw SonoriBridgeError.runtimeInitializationFailed }
        self.runtime = validPtr
        let initial = try Self.fetchSnapshot(from: validPtr, decoder: decoder)
        self.snapshot = initial
        self.snapshotSubject = CurrentValueSubject(initial)
        self.lineupStore = SurfaceStore(LineupWallSurfaceState(snapshot: initial))
        self.statusHeadlineStore = SurfaceStore(initial.menuBar.statusHeadline)
        self.voiceDrawerStore = SurfaceStore(VoiceDrawerSurfaceState(snapshot: initial))
        self.settingsStore = SurfaceStore(ShellSettingsSurfaceState(snapshot: initial))
        self.onboardingStore = SurfaceStore(OnboardingSurfaceState(snapshot: initial))
        self.menuBarPanelStore = SurfaceStore(MenuBarPanelSurfaceState(snapshot: initial))
        self.bulletinStore = SurfaceStore(initial.bulletin)
        self.lastPolledRevision = initial.revision
        self.snapshotDecodeCount = 1
    }

    deinit {
        if let source = wakeupSource {
            source.cancel()
        }
        fallbackTimer?.invalidate()
        if let rt = runtime { sonori_runtime_destroy(rt) }
    }

    public func shutdown() {
        stopPolling()
        if let rt = runtime {
            sonori_runtime_destroy(rt)
            runtime = nil
        }
    }

    public func versionSnapshotJson() -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        if let data = try? encoder.encode(snapshot) {
            return String(decoding: data, as: UTF8.self)
        }
        return #"{"apiVersion":1}"#
    }

    public func startPolling(interval: TimeInterval = 0.05) {
        stopPolling()
        guard let rt = runtime else { return }
        let rawFd = sonori_runtime_wakeup_fd(rt)
        if rawFd >= 0 {
            let dupFd = Darwin.fcntl(rawFd, F_DUPFD_CLOEXEC, 0)
            if dupFd >= 0 {
                let source = DispatchSource.makeReadSource(fileDescriptor: dupFd, queue: .main)
                source.setEventHandler { [weak self] in
                    guard let self = self, self.runtime != nil else {
                        var buf = [UInt8](repeating: 0, count: 64)
                        while Darwin.read(dupFd, &buf, buf.count) > 0 {}
                        return
                    }
                    _ = try? self.pollOnce()
                }
                source.setCancelHandler {
                    Darwin.close(dupFd)
                }
                source.resume()
                wakeupSource = source
                return
            }
        }
        let timer = Timer(timeInterval: interval, repeats: true) { [weak self] _ in
            Task { @MainActor [weak self] in _ = try? self?.pollOnce() }
        }
        timer.tolerance = max(0.01, interval * 0.5)
        RunLoop.main.add(timer, forMode: .common)
        fallbackTimer = timer
    }

    public func stopPolling() {
        if let source = wakeupSource {
            source.cancel()
            wakeupSource = nil
        }
        fallbackTimer?.invalidate()
        fallbackTimer = nil
    }

    @discardableResult
    public func pollOnce(force: Bool = false) throws -> Bool {
        guard let rt = runtime else { return false }
        if !force {
            let rev = sonori_runtime_poll_revision(rt)
            guard rev != lastPolledRevision else { return false }
        }
        let next = try Self.fetchSnapshot(from: rt, decoder: decoder)
        lastPolledRevision = next.revision
        snapshotDecodeCount += 1
        applySnapshot(next)
        return true
    }

    private func applySnapshot(_ next: WorkbenchSnapshot) {
        snapshot = next
        lineupStore.update(LineupWallSurfaceState(snapshot: next))
        statusHeadlineStore.update(next.menuBar.statusHeadline)
        voiceDrawerStore.update(VoiceDrawerSurfaceState(snapshot: next))
        settingsStore.update(ShellSettingsSurfaceState(snapshot: next))
        onboardingStore.update(OnboardingSurfaceState(snapshot: next))
        menuBarPanelStore.update(MenuBarPanelSurfaceState(snapshot: next))
        bulletinStore.update(next.bulletin)
        snapshotSubject.send(next)
    }

    public func dispatch(_ intent: HostIntent) throws {
        guard let rt = runtime else { throw SonoriBridgeError.runtimeInitializationFailed }
        let data = try JSONSerialization.data(withJSONObject: intent.jsonObject())
        let json = String(decoding: data, as: UTF8.self)
        let status = json.withCString { sonori_runtime_dispatch_intent_json(rt, $0) }
        guard status == SONORI_STATUS_OK else { throw SonoriBridgeError.intentDispatchFailed(status) }
        _ = try pollOnce(force: true)
    }

    public func send(_ intent: HostIntent) { try? dispatch(intent) }

    public func dispatchCredentialAction(_ action: HostCredentialAction) throws {
        guard let rt = runtime else { throw SonoriBridgeError.runtimeInitializationFailed }
        let data = try JSONSerialization.data(withJSONObject: action.jsonObject())
        let json = String(decoding: data, as: UTF8.self)
        let status = json.withCString { sonori_runtime_credential_action_json(rt, $0) }
        guard status == SONORI_STATUS_OK else { throw SonoriBridgeError.credentialActionFailed(status) }
        _ = try pollOnce(force: true)
    }

    private static func fetchSnapshot(from rt: OpaquePointer, decoder: JSONDecoder) throws -> WorkbenchSnapshot {
        guard let rawPtr = sonori_runtime_snapshot_json(rt) else { throw SonoriBridgeError.snapshotUnavailable }
        defer { sonori_string_free(rawPtr) }
        let data = Data(bytes: rawPtr, count: strlen(rawPtr))
        do { return try decoder.decode(WorkbenchSnapshot.self, from: data) }
        catch { throw SonoriBridgeError.snapshotDecodeFailed(String(describing: error)) }
    }
}
