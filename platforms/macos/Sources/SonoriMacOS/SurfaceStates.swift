import CSonoriHostAPI
import Foundation
import Observation

public final class BridgeObserverToken: @unchecked Sendable {
    private let lock = NSLock()
    private var onCancel: (@Sendable () -> Void)?

    init(onCancel: @escaping @Sendable () -> Void) {
        self.onCancel = onCancel
    }

    public func cancel() {
        lock.lock()
        let cancel = onCancel
        onCancel = nil
        lock.unlock()
        cancel?()
    }

    deinit {
        cancel()
    }
}

final class BridgeRuntimeResources: @unchecked Sendable {
    private let lock = NSLock()
    private var runtime: OpaquePointer?
    private var wakeupSource: DispatchSourceRead?
    private var fallbackTimer: DispatchSourceTimer?

    init(runtime: OpaquePointer) {
        self.runtime = runtime
    }

    func getRuntime() -> OpaquePointer? {
        lock.lock()
        defer { lock.unlock() }
        return runtime
    }

    func setPolling(wakeup: DispatchSourceRead?, fallback: DispatchSourceTimer?) {
        lock.lock()
        let prevWakeup = wakeupSource
        let prevTimer = fallbackTimer
        wakeupSource = wakeup
        fallbackTimer = fallback
        lock.unlock()
        prevWakeup?.cancel()
        prevTimer?.cancel()
    }

    func stopPolling() {
        setPolling(wakeup: nil, fallback: nil)
    }

    func shutdown() {
        lock.lock()
        let prevWakeup = wakeupSource
        let prevTimer = fallbackTimer
        let rt = runtime
        wakeupSource = nil
        fallbackTimer = nil
        runtime = nil
        lock.unlock()
        prevWakeup?.cancel()
        prevTimer?.cancel()
        if let rt {
            sonori_runtime_destroy(rt)
        }
    }

    deinit {
        shutdown()
    }
}

@MainActor
@Observable
public final class SurfaceStore<Value: Equatable> {
    public private(set) var value: Value
    @ObservationIgnored public private(set) var emissionCount: Int = 0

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
    public let viewModel: LineupWallViewModel

    public init(lineupWall: LineupWallSnapshot, isDrawerOpen: Bool) {
        self.lineupWall = lineupWall
        self.isDrawerOpen = isDrawerOpen
        self.viewModel = LineupWallViewModel(snapshot: lineupWall, isDrawerOpen: isDrawerOpen)
    }

    public init(snapshot: WorkbenchSnapshot) {
        self.init(lineupWall: snapshot.lineupWall, isDrawerOpen: snapshot.voiceDrawer.isOpen)
    }
}

public struct VoiceDrawerSurfaceState: Equatable, Sendable {
    public let voiceDrawer: VoiceDrawerSnapshot
    public let recentDeliveries: [RecentDeliverySnapshot]
    public let viewModel: LineupVoiceDrawerViewModel

    public init(voiceDrawer: VoiceDrawerSnapshot, recentDeliveries: [RecentDeliverySnapshot]) {
        self.voiceDrawer = voiceDrawer
        self.recentDeliveries = recentDeliveries
        self.viewModel = LineupVoiceDrawerViewModel(snapshot: voiceDrawer)
    }

    public init(snapshot: WorkbenchSnapshot) {
        let targetSource = snapshot.voiceDrawer.targetSpeaker?.source ?? "codex"
        let filtered = snapshot.recentDeliveries.filter { $0.speaker.source == targetSource }
        self.init(voiceDrawer: snapshot.voiceDrawer, recentDeliveries: filtered)
    }
}

public struct ShellSettingsSurfaceState: Equatable, Sendable {
    public let settings: ShellSettingsSnapshot
    public let isVoiceDrawerOpen: Bool
    public let voiceDrawerTarget: SpeakerIdentity?
    public let viewModel: ShellSettingsViewModel

    public init(
        settings: ShellSettingsSnapshot,
        isVoiceDrawerOpen: Bool,
        voiceDrawerTarget: SpeakerIdentity? = nil
    ) {
        self.settings = settings
        self.isVoiceDrawerOpen = isVoiceDrawerOpen
        self.voiceDrawerTarget = voiceDrawerTarget
        self.viewModel = ShellSettingsViewModel(snapshot: settings)
    }

    public init(snapshot: WorkbenchSnapshot) {
        self.init(
            settings: snapshot.settings,
            isVoiceDrawerOpen: snapshot.voiceDrawer.isOpen,
            voiceDrawerTarget: snapshot.voiceDrawer.targetSpeaker
        )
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

public struct ShellStatePatch: Codable, Equatable, Sendable {
    public let activationPolicy: ActivationPolicy
    public let visibleWindows: [ShellWindowId]
    public let keyWindow: ShellWindowId?
    public let relaunchRequested: Bool?
}

public struct WorkbenchSurfacePatch: Codable, Equatable, Sendable {
    public let apiVersion: UInt32
    public let revision: UInt64
    public let shell: ShellStatePatch?
    public let menuBar: MenuBarSnapshot?
    public let nowPlaying: NowPlayingSnapshot?
    public let recentDeliveries: [RecentDeliverySnapshot]?
    public let capsule: CapsulePanelState?
    public let bulletin: BulletinOverlaySnapshot?
    public let lineupWall: LineupWallSnapshot?
    public let voiceDrawer: VoiceDrawerSnapshot?
    public let settings: ShellSettingsSnapshot?
    public let onboarding: OnboardingSnapshot?
}
