import AppKit

public struct MenuBarPanelViewModel: Equatable, Sendable {
    public let width: CGFloat = MenuBarPanel.panelWidth
    public let padding: CGFloat = MenuBarPanel.panelPadding
    public let phaseIdentifier: String
    public let pendingIdentifier: String = "sonori.menu.pending"
    public let pauseIdentifier: String
    public let skipIdentifier: String
    public let quietIdentifier: String
    public let lineupButtonIdentifier: String = "sonori.menu.lineup"
    public let settingsButtonIdentifier: String = "sonori.menu.settings"
    public let quitButtonIdentifier: String = "panelQuit"
    public let statusHeadline: String
    public let pendingBadgeText: String
    public let pauseButtonTitle: String
    public let isQuietActive: Bool
    public let visibleDeliveries: [RecentDeliverySnapshot]
    public let showsEmptyState: Bool

    public init(snapshot: WorkbenchSnapshot) {
        self.init(surface: MenuBarPanelSurfaceState(snapshot: snapshot))
    }

    public init(surface: MenuBarPanelSurfaceState) {
        self.phaseIdentifier = surface.menuBar.axMenuPhase
        self.pauseIdentifier = surface.nowPlaying.axPauseId
        self.skipIdentifier = surface.nowPlaying.axSkipId
        self.quietIdentifier = surface.nowPlaying.axQuietId
        self.statusHeadline = surface.menuBar.statusHeadline
        self.pendingBadgeText = surface.menuBar.pendingBadgeText
        self.pauseButtonTitle = surface.nowPlaying.isPaused ? "继续" : "暂停"
        self.isQuietActive = surface.menuBar.manualDnd || surface.menuBar.quietMode != .off
        self.visibleDeliveries = Array(surface.recentDeliveries.prefix(3))
        self.showsEmptyState = surface.recentDeliveries.isEmpty
    }
}

private struct MonitorTokenBox: @unchecked Sendable {
    let token: Any
}

private final class PanelMonitorBag: @unchecked Sendable {
    private let lock = NSLock()
    private var globalMouseMonitor: MonitorTokenBox?
    private var localMouseMonitor: MonitorTokenBox?
    private var resignActiveObserver: MonitorTokenBox?

    func setMonitors(global: Any?, local: Any?, observer: NSObjectProtocol?) {
        lock.lock()
        globalMouseMonitor = global.map { MonitorTokenBox(token: $0) }
        localMouseMonitor = local.map { MonitorTokenBox(token: $0) }
        resignActiveObserver = observer.map { MonitorTokenBox(token: $0) }
        lock.unlock()
    }

    func currentMonitors() -> (Any?, Any?, NSObjectProtocol?) {
        lock.lock()
        defer { lock.unlock() }
        return (
            globalMouseMonitor?.token,
            localMouseMonitor?.token,
            resignActiveObserver?.token as? NSObjectProtocol
        )
    }

    func clearAll() {
        lock.lock()
        let g = globalMouseMonitor
        let l = localMouseMonitor
        let o = resignActiveObserver
        globalMouseMonitor = nil
        localMouseMonitor = nil
        resignActiveObserver = nil
        lock.unlock()

        let remove: @Sendable () -> Void = {
            if let g { NSEvent.removeMonitor(g.token) }
            if let l { NSEvent.removeMonitor(l.token) }
            if let o { NotificationCenter.default.removeObserver(o.token) }
        }
        if Thread.isMainThread {
            remove()
        } else {
            DispatchQueue.main.async(execute: remove)
        }
    }

    deinit {
        clearAll()
    }
}

@MainActor
public final class MenuBarPanel: ResidentOverlayPanel {
    nonisolated public static let panelWidth: CGFloat = 300
    nonisolated public static let panelPadding: CGFloat = 12
    nonisolated public static let defaultHeight: CGFloat = 420
    nonisolated public static let minHeight: CGFloat = 240

    public let bridge: SonoriBridge
    public var onRequestQuit: (@MainActor () -> Void)?
    public var onRequestOpenShellWindow: (@MainActor (ShellWindowId) -> Void)?
    public var onRequestNavigate: (@MainActor (ShellWindowId, HostIntent) -> Void)?
    public private(set) var lastCopiedText: String?
    public var statusBarWindowProvider: (@MainActor () -> NSWindow?)?
    internal var isReconcilingVisibility = false

    private var rootView: MenuBarPanelView?
    private let panelContent = OverlayContent(width: MenuBarPanel.panelWidth)
    private let monitorBag = PanelMonitorBag()
    private var isTransientMonitoringActive = false
    private var monitoringGeneration: UInt64 = 0
    private var panelObserverToken: BridgeObserverToken?
    private var needsApplyBeforePresent = false
    private var lastAppliedMenuBarState: MenuBarPanelSurfaceState?

    public init(bridge: SonoriBridge, onRequestQuit: (@MainActor () -> Void)? = nil) {
        self.bridge = bridge
        self.onRequestQuit = onRequestQuit
        super.init(contentRect: NSRect(x: 0, y: 0, width: Self.panelWidth, height: Self.defaultHeight))
        self.level = .statusBar
        self.collectionBehavior = [.transient, .moveToActiveSpace, .fullScreenAuxiliary]
        self.setAccessibilityIdentifier("menuPanelPreview")

        self.contentView = panelContent
        self.apply(snapshot: bridge.snapshot, visibleFrame: NSScreen.main?.visibleFrame)

        panelObserverToken = bridge.observeMenuBarPanel { [weak self] nextState in
            guard let self else { return }
            if self.lastAppliedMenuBarState == nextState {
                self.needsApplyBeforePresent = false
                return
            }
            guard self.isVisible else {
                self.needsApplyBeforePresent = true
                return
            }
            let frame = self.statusBarWindowProvider?()?.screen?.visibleFrame ?? NSScreen.main?.visibleFrame
            self.apply(snapshot: self.bridge.snapshot, visibleFrame: frame)
        }
    }

    override public var canBecomeKey: Bool { true }
    override public var canBecomeMain: Bool { false }

    public var currentViewModel: MenuBarPanelViewModel {
        MenuBarPanelViewModel(snapshot: bridge.snapshot)
    }

    private func makeRootView(surface: MenuBarPanelSurfaceState) -> MenuBarPanelView {
        MenuBarPanelView(
            bridge: bridge,
            surface: surface,
            onCopyExcerpt: { [weak self] text in self?.copyExcerptToPasteboard(text) },
            onQuit: { [weak self] in self?.triggerQuit() },
            onOpenShellWindow: { [weak self] kind in self?.requestOpenShellWindow(kind) },
            onNavigate: { [weak self] kind, intent in self?.requestNavigate(kind, intent: intent) }
        )
    }

    public func applyIfNeededBeforePresent(visibleFrame: NSRect? = nil) {
        guard needsApplyBeforePresent else { return }
        let frame = visibleFrame ?? statusBarWindowProvider?()?.screen?.visibleFrame ?? NSScreen.main?.visibleFrame
        apply(snapshot: bridge.snapshot, visibleFrame: frame)
    }

    internal func applyIfNeededBeforePresent(snapshot: WorkbenchSnapshot, visibleFrame: NSRect? = nil) {
        let targetState = MenuBarPanelSurfaceState(snapshot: snapshot)
        guard needsApplyBeforePresent || lastAppliedMenuBarState != targetState else { return }
        let frame = visibleFrame ?? statusBarWindowProvider?()?.screen?.visibleFrame ?? NSScreen.main?.visibleFrame
        apply(snapshot: snapshot, visibleFrame: frame)
    }

    override public func presentOverlay(makeKeyPanel: Bool) {
        applyIfNeededBeforePresent()
        super.presentOverlay(makeKeyPanel: makeKeyPanel)
    }

    public func apply(snapshot: WorkbenchSnapshot, visibleFrame: NSRect? = NSScreen.main?.visibleFrame) {
        let surface = MenuBarPanelSurfaceState(snapshot: snapshot)
        lastAppliedMenuBarState = surface
        needsApplyBeforePresent = false
        if let rootView {
            rootView.render(surface)
        } else {
            let root = makeRootView(surface: surface)
            rootView = root
            panelContent.display(root, width: Self.panelWidth)
        }
        let fittingHeight = ceil(panelContent.measuredFittingSize().height)
        let maxAllowed = max(Self.minHeight, (visibleFrame?.height ?? 900) - 24)
        let targetHeight = min(max(fittingHeight, Self.minHeight), maxAllowed)
        let previousTopY = frame.maxY
        let nextSize = NSSize(width: Self.panelWidth, height: targetHeight)
        if isVisible {
            setFrame(
                NSRect(x: frame.origin.x, y: previousTopY - targetHeight, width: nextSize.width, height: nextSize.height),
                display: true
            )
        } else {
            setContentSize(nextSize)
        }
    }

    public func triggerDismiss() {
        orderOut(nil)
    }

    override public func orderOut(_ sender: Any?) {
        let shouldSyncClose = !isReconcilingVisibility
            && (bridge.snapshot.menuBar.isPanelOpen || bridge.snapshot.visibleWindows.contains(.menuPanelPreview))
        setTransientMonitoringActive(false)
        super.orderOut(sender)
        if shouldSyncClose {
            isReconcilingVisibility = true
            defer { isReconcilingVisibility = false }
            bridge.send(.closeWindow(.menuPanelPreview))
        }
    }

    override public func cancelOperation(_ sender: Any?) {
        triggerDismiss()
    }

    override public func sendEvent(_ event: NSEvent) {
        if event.type == .keyDown && event.keyCode == 53 && event.modifierFlags.intersection([.command, .option, .control]).isEmpty {
            triggerDismiss()
            return
        }
        super.sendEvent(event)
    }

    override public func resignKey() {
        super.resignKey()
        if let statusWin = statusBarWindowProvider?(), NSApplication.shared.currentEvent?.window === statusWin {
            return
        }
        if !isReconcilingVisibility && isVisible && RunLoop.current.currentMode != .eventTracking {
            triggerDismiss()
        }
    }

    public func setTransientMonitoringActive(_ active: Bool) {
        guard active != isTransientMonitoringActive else { return }
        isTransientMonitoringActive = active
        monitoringGeneration &+= 1
        let generation = monitoringGeneration
        if active {
            var (g, l, o) = monitorBag.currentMonitors()
            if g == nil {
                g = NSEvent.addGlobalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] _ in
                    Task { @MainActor [weak self] in
                        guard let self, self.isTransientMonitoringActive, self.monitoringGeneration == generation else { return }
                        self.triggerDismiss()
                    }
                }
            }
            if l == nil {
                l = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] event in
                    guard let self else { return event }
                    if event.window === self { return event }
                    if let statusWin = self.statusBarWindowProvider?(), event.window === statusWin { return event }
                    if let win = event.window, win.level.rawValue >= NSWindow.Level.popUpMenu.rawValue { return event }
                    Task { @MainActor [weak self] in
                        guard let self, self.isTransientMonitoringActive, self.monitoringGeneration == generation else { return }
                        self.triggerDismiss()
                    }
                    return event
                }
            }
            if o == nil {
                o = NotificationCenter.default.addObserver(
                    forName: NSApplication.didResignActiveNotification, object: nil, queue: .main
                ) { [weak self] _ in
                    Task { @MainActor [weak self] in
                        guard let self, self.isTransientMonitoringActive, self.monitoringGeneration == generation else { return }
                        self.triggerDismiss()
                    }
                }
            }
            monitorBag.setMonitors(global: g, local: l, observer: o)
        } else {
            monitorBag.clearAll()
        }
    }

    override public func performKeyEquivalent(with event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection([.command, .shift, .option, .control])
        let key = event.charactersIgnoringModifiers?.lowercased()
        if flags == [.command] && key == "q" { triggerQuit(); return true }
        if flags == [.command] && key == "l" { bridge.send(.triggerShortcut(.lineupToggle)); return true }
        if flags == [.command] && key == "," { bridge.send(.triggerShortcut(.settingsOpen)); return true }
        if flags == [.command, .shift] && key == "d" { bridge.send(.triggerShortcut(.playbackQuiet)); return true }
        if flags == [.command, .shift] && key == " " { bridge.send(.triggerShortcut(.playbackTogglePause)); return true }
        let rightArrow = String(UnicodeScalar(NSRightArrowFunctionKey)!)
        if flags == [.command, .shift] && (event.specialKey == .rightArrow || event.charactersIgnoringModifiers == rightArrow) {
            bridge.send(.triggerShortcut(.playbackSkip))
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    public func triggerPauseResume() { bridge.send(.togglePause) }
    public func triggerSkip() { bridge.send(.skipPlayback) }
    public func triggerQuietToggle() {
        let next = !(bridge.snapshot.menuBar.manualDnd || bridge.snapshot.menuBar.quietMode != .off)
        bridge.send(.toggleQuiet(next))
    }

    private func requestOpenShellWindow(_ kind: ShellWindowId) {
        if let onRequestOpenShellWindow {
            onRequestOpenShellWindow(kind)
        } else {
            bridge.send(.openWindow(kind))
        }
    }

    private func requestNavigate(_ kind: ShellWindowId, intent: HostIntent) {
        if let onRequestNavigate {
            onRequestNavigate(kind, intent)
        } else {
            bridge.send(intent)
        }
    }

    public func triggerQuit() {
        if let onRequestQuit {
            onRequestQuit()
        } else {
            NSApplication.shared.terminate(nil)
        }
    }

    public func copyExcerptToPasteboard(_ text: String) {
        lastCopiedText = text
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setString(text, forType: .string)
    }
}
