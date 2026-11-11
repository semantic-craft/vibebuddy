import AppKit
import SwiftUI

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
        self.phaseIdentifier = snapshot.menuBar.axMenuPhase
        self.pauseIdentifier = snapshot.nowPlaying.axPauseId
        self.skipIdentifier = snapshot.nowPlaying.axSkipId
        self.quietIdentifier = snapshot.nowPlaying.axQuietId
        self.statusHeadline = snapshot.menuBar.statusHeadline
        self.pendingBadgeText = snapshot.menuBar.pendingBadgeText
        self.pauseButtonTitle = snapshot.nowPlaying.isPaused ? "继续" : "暂停"
        self.isQuietActive = snapshot.menuBar.manualDnd || snapshot.menuBar.quietMode != .off
        self.visibleDeliveries = Array(snapshot.recentDeliveries.prefix(3))
        self.showsEmptyState = snapshot.recentDeliveries.isEmpty
    }
}

@MainActor
public final class MenuBarPanel: NSPanel {
    nonisolated public static let panelWidth: CGFloat = 300
    nonisolated public static let panelPadding: CGFloat = 12
    nonisolated public static let defaultHeight: CGFloat = 420
    nonisolated public static let minHeight: CGFloat = 240

    public let bridge: SonoriBridge
    public var onRequestQuit: (@MainActor () -> Void)?
    public private(set) var lastCopiedText: String?
    public var statusBarWindowProvider: (@MainActor () -> NSWindow?)?
    internal var isReconcilingVisibility = false

    private var hostingView: FirstMouseHostingView<MenuBarPanelView>!
    private var globalMouseMonitor: Any?
    private var localMouseMonitor: Any?
    private var resignActiveObserver: NSObjectProtocol?
    private var isTransientMonitoringActive = false

    public init(bridge: SonoriBridge, onRequestQuit: (@MainActor () -> Void)? = nil) {
        self.bridge = bridge
        self.onRequestQuit = onRequestQuit
        let rect = NSRect(x: 0, y: 0, width: Self.panelWidth, height: Self.defaultHeight)
        super.init(
            contentRect: rect,
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        self.isOpaque = false
        self.backgroundColor = .clear
        self.hasShadow = true
        self.hidesOnDeactivate = false
        self.isFloatingPanel = true
        self.level = .statusBar
        self.collectionBehavior = [.transient, .moveToActiveSpace, .fullScreenAuxiliary]
        self.isMovableByWindowBackground = false
        self.setAccessibilityIdentifier("menuPanelPreview")

        let host = FirstMouseHostingView(
            rootView: MenuBarPanelView(
                bridge: bridge,
                snapshot: bridge.snapshot,
                onCopyExcerpt: { [weak self] text in self?.copyExcerptToPasteboard(text) },
                onQuit: { [weak self] in self?.triggerQuit() }
            )
        )
        self.hostingView = host
        self.contentView = host
        self.apply(snapshot: bridge.snapshot, visibleFrame: NSScreen.main?.visibleFrame)
    }

    deinit {
        if let monitor = globalMouseMonitor {
            NSEvent.removeMonitor(monitor)
        }
        if let monitor = localMouseMonitor {
            NSEvent.removeMonitor(monitor)
        }
        if let obs = resignActiveObserver {
            NotificationCenter.default.removeObserver(obs)
        }
    }

    override public var canBecomeKey: Bool { true }
    override public var canBecomeMain: Bool { false }

    public var currentViewModel: MenuBarPanelViewModel {
        MenuBarPanelViewModel(snapshot: bridge.snapshot)
    }

    private func makeRootView(snapshot: WorkbenchSnapshot? = nil) -> MenuBarPanelView {
        MenuBarPanelView(
            bridge: bridge,
            snapshot: snapshot,
            onCopyExcerpt: { [weak self] text in self?.copyExcerptToPasteboard(text) },
            onQuit: { [weak self] in self?.triggerQuit() }
        )
    }

    public func apply(snapshot: WorkbenchSnapshot, visibleFrame: NSRect? = NSScreen.main?.visibleFrame) {
        hostingView.rootView = makeRootView(snapshot: snapshot)
        hostingView.invalidateIntrinsicContentSize()
        hostingView.layoutSubtreeIfNeeded()
        let fittingHeight = ceil(hostingView.fittingSize.height)
        let maxAllowed = max(Self.minHeight, (visibleFrame?.height ?? 900) - 24)
        let targetHeight = min(max(fittingHeight, Self.minHeight), maxAllowed)
        setContentSize(NSSize(width: Self.panelWidth, height: targetHeight))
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
        if !isReconcilingVisibility && isVisible && RunLoop.current.currentMode != .eventTracking {
            triggerDismiss()
        }
    }

    public func setTransientMonitoringActive(_ active: Bool) {
        guard active != isTransientMonitoringActive else { return }
        isTransientMonitoringActive = active
        if active {
            if globalMouseMonitor == nil {
                globalMouseMonitor = NSEvent.addGlobalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] _ in
                    Task { @MainActor [weak self] in self?.triggerDismiss() }
                }
            }
            if localMouseMonitor == nil {
                localMouseMonitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] event in
                    guard let self else { return event }
                    if event.window === self { return event }
                    if let statusWin = self.statusBarWindowProvider?(), event.window === statusWin { return event }
                    if let win = event.window, win.level.rawValue >= NSWindow.Level.popUpMenu.rawValue { return event }
                    self.triggerDismiss()
                    return event
                }
            }
            if resignActiveObserver == nil {
                resignActiveObserver = NotificationCenter.default.addObserver(
                    forName: NSApplication.didResignActiveNotification, object: nil, queue: .main
                ) { [weak self] _ in
                    Task { @MainActor [weak self] in self?.triggerDismiss() }
                }
            }
        } else {
            if let monitor = globalMouseMonitor { NSEvent.removeMonitor(monitor); globalMouseMonitor = nil }
            if let monitor = localMouseMonitor { NSEvent.removeMonitor(monitor); localMouseMonitor = nil }
            if let obs = resignActiveObserver { NotificationCenter.default.removeObserver(obs); resignActiveObserver = nil }
        }
    }

    override public func performKeyEquivalent(with event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask).subtracting([.numericPad, .function])
        let key = event.charactersIgnoringModifiers?.lowercased()
        if flags == [.command] && key == "q" { triggerQuit(); return true }
        if flags == [.command] && key == "l" { triggerOpenLineup(); return true }
        if flags == [.command] && key == "," { triggerOpenSettings(); return true }
        if flags == [.command, .shift] && key == "d" { triggerQuietToggle(); return true }
        if flags == [.command, .shift] && key == " " { triggerPauseResume(); return true }
        let rightArrow = String(UnicodeScalar(NSRightArrowFunctionKey)!)
        if flags == [.command, .shift] && (event.specialKey == .rightArrow || event.charactersIgnoringModifiers == rightArrow) {
            triggerSkip(); return true
        }
        return super.performKeyEquivalent(with: event)
    }

    public func triggerPauseResume() { bridge.send(.togglePause) }
    public func triggerSkip() { bridge.send(.skipPlayback) }
    public func triggerQuietToggle() {
        let next = !(bridge.snapshot.menuBar.manualDnd || bridge.snapshot.menuBar.quietMode != .off)
        bridge.send(.toggleQuiet(next))
    }
    public func triggerSelectGlobalPersona(_ personaId: String) {
        let normalized: String? = personaId == "standard" ? nil : personaId
        bridge.send(.setGlobalPersona(normalized))
    }
    public func triggerManagePersonas() {
        bridge.send(.openWindow(.settings))
        bridge.send(.selectSettingsPanel(.personas))
    }
    public func triggerReplayReport(_ reportId: String) { bridge.send(.retryReport(reportId)) }
    public func triggerInspectSpeakerInLineup(_ speaker: SpeakerIdentity) {
        bridge.send(.openWindow(.lineup))
        bridge.send(.selectLineupSpeaker(speaker))
    }
    public func triggerInspectPlatformDefault(_ platformId: String) {
        bridge.send(.openWindow(.lineup))
        bridge.send(.selectLineupSpeaker(.platformSpeaker(platformId)))
    }
    public func triggerOpenLineup() { bridge.send(.openWindow(.lineup)) }
    public func triggerOpenSettings() { bridge.send(.openWindow(.settings)) }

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

public struct MenuBarPanelView: View {
    @ObservedObject public var bridge: SonoriBridge
    public var snapshot: WorkbenchSnapshot?
    public var onCopyExcerpt: (String) -> Void
    public var onQuit: () -> Void
    @Environment(\.colorScheme) private var colorScheme

    public init(
        bridge: SonoriBridge,
        snapshot: WorkbenchSnapshot? = nil,
        onCopyExcerpt: @escaping (String) -> Void = { _ in },
        onQuit: @escaping () -> Void = {}
    ) {
        self.bridge = bridge
        self.snapshot = snapshot
        self.onCopyExcerpt = onCopyExcerpt
        self.onQuit = onQuit
    }

    private var canvasColor: Color {
        colorScheme == .dark
            ? Color(.sRGB, red: 0.110, green: 0.106, blue: 0.098, opacity: 1)
            : Color(.sRGB, red: 0.980, green: 0.973, blue: 0.960, opacity: 1)
    }

    private var cardColor: Color {
        colorScheme == .dark
            ? Color(.sRGB, red: 0.150, green: 0.141, blue: 0.130, opacity: 1)
            : Color(.sRGB, red: 0.953, green: 0.941, blue: 0.918, opacity: 1)
    }

    public var body: some View {
        let currentSnapshot = snapshot ?? bridge.snapshot
        let vm = MenuBarPanelViewModel(snapshot: currentSnapshot)
        VStack(alignment: .leading, spacing: 10) {
            statusHeader(vm: vm, currentSnapshot: currentSnapshot)
            broadcastModeBar(currentSnapshot: currentSnapshot)
            nowPlayingCard(vm: vm, currentSnapshot: currentSnapshot)
            globalPersonaSection(currentSnapshot: currentSnapshot)
            recentDeliveriesSection(vm: vm)
            Divider().opacity(0.4)
            bottomActionsSection(vm: vm)
        }
        .padding(MenuBarPanel.panelPadding)
        .frame(width: MenuBarPanel.panelWidth)
        .background(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(canvasColor)
                .overlay(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .strokeBorder(Color.primary.opacity(0.12), lineWidth: 1)
                )
        )
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    private func statusHeader(vm: MenuBarPanelViewModel, currentSnapshot: WorkbenchSnapshot) -> some View {
        HStack(spacing: 6) {
            Circle()
                .fill(phaseDotColor(for: currentSnapshot.menuBar.bellState))
                .frame(width: 7, height: 7)
            Text(vm.statusHeadline)
                .font(.system(size: 12, weight: .semibold))
                .accessibilityIdentifier(vm.phaseIdentifier)
            Spacer()
            Text(vm.pendingBadgeText)
                .font(.system(size: 11).monospacedDigit())
                .foregroundStyle(.secondary)
                .accessibilityIdentifier(vm.pendingIdentifier)
        }
    }

    private func broadcastModeBar(currentSnapshot: WorkbenchSnapshot) -> some View {
        HStack(spacing: 6) {
            ForEach(BroadcastMode.allCases, id: \.self) { mode in
                let selected = currentSnapshot.menuBar.broadcastMode == mode
                Button(mode.title) { bridge.send(.setBroadcastMode(mode)) }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .font(.system(size: 11, weight: selected ? .semibold : .regular))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .frame(maxWidth: .infinity)
                    .background(
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .fill(Color.primary.opacity(selected ? 0.15 : 0.05))
                    )
                    .accessibilityIdentifier("sonori.menu.mode.\(mode.rawValue)")
            }
        }
    }

    private func nowPlayingCard(vm: MenuBarPanelViewModel, currentSnapshot: WorkbenchSnapshot) -> some View {
        let np = currentSnapshot.nowPlaying
        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(np.speakerTitle).font(.system(size: 12, weight: .semibold)).lineLimit(1)
                Spacer()
                Text(np.voiceSummary).font(.system(size: 11)).foregroundStyle(.secondary).lineLimit(1)
            }
            Text(np.bodyText).font(.system(size: 12)).foregroundStyle(.primary.opacity(0.88)).lineLimit(3).frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 6) {
                Button(vm.pauseButtonTitle) { bridge.send(.togglePause) }
                    .disabled(!np.canPauseOrResume).frame(maxWidth: .infinity).accessibilityIdentifier(vm.pauseIdentifier)
                Button("跳过") { bridge.send(.skipPlayback) }
                    .disabled(!np.canSkip).frame(maxWidth: .infinity).accessibilityIdentifier(vm.skipIdentifier)
                Button(vm.isQuietActive ? "关闭勿扰" : "勿扰") { bridge.send(.toggleQuiet(!vm.isQuietActive)) }
                    .frame(maxWidth: .infinity).accessibilityIdentifier(vm.quietIdentifier)
            }
            .controlSize(.small)
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: 8).fill(cardColor).overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Color.primary.opacity(0.12), lineWidth: 1))
        )
    }

    private func globalPersonaSection(currentSnapshot: WorkbenchSnapshot) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("全局人设")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(.secondary)
                Spacer()
                Button("管理…") {
                    bridge.send(.openWindow(.settings))
                    bridge.send(.selectSettingsPanel(.personas))
                }
                .buttonStyle(.plain)
                .focusEffectDisabled()
                .font(.system(size: 11))
                .foregroundStyle(.secondary)
                .accessibilityIdentifier("sonori.persona.settings")
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(currentSnapshot.menuBar.personaChips) { chip in
                        Button(chip.title) {
                            let target: String? = chip.id == "standard" ? nil : chip.id
                            bridge.send(.setGlobalPersona(target))
                        }
                        .buttonStyle(.plain)
                        .focusEffectDisabled()
                        .font(.system(size: 11, weight: chip.isSelected ? .semibold : .regular))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(
                            Capsule()
                                .fill(Color.primary.opacity(chip.isSelected ? 0.15 : 0.06))
                        )
                        .accessibilityIdentifier(chip.axId)
                    }
                }
            }
        }
    }

    private func recentDeliveriesSection(vm: MenuBarPanelViewModel) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("最近播报")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(.secondary)
            if vm.showsEmptyState {
                Text("尚未收到智能体回报")
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.vertical, 6)
            } else {
                ForEach(vm.visibleDeliveries) { item in
                    Button {
                        bridge.send(.retryReport(item.reportId))
                    } label: {
                        HStack(alignment: .top, spacing: 8) {
                            Circle()
                                .fill(Color.primary.opacity(0.25))
                                .frame(width: 6, height: 6)
                                .padding(.top, 5)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.speakerLabel)
                                    .font(.system(size: 11, weight: .medium))
                                    .lineLimit(1)
                                Text(item.bodyExcerpt)
                                    .font(.system(size: 11))
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                            Spacer()
                        }
                        .padding(.vertical, 3)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .contextMenu {
                        Button("复制原文") { onCopyExcerpt(item.bodyExcerpt) }
                        Button("在阵容里调整…") {
                            bridge.send(.openWindow(.lineup))
                            bridge.send(.selectLineupSpeaker(item.speaker))
                        }
                        Button("平台默认…") {
                            bridge.send(.openWindow(.lineup))
                            bridge.send(.selectLineupSpeaker(.platformSpeaker(item.platformId)))
                        }
                    }
                }
            }
        }
    }

    private func bottomActionsSection(vm: MenuBarPanelViewModel) -> some View {
        VStack(spacing: 6) {
            HStack(spacing: 6) {
                Button("阵容 ⌘L") { bridge.send(.openWindow(.lineup)) }
                    .frame(maxWidth: .infinity)
                    .accessibilityIdentifier(vm.lineupButtonIdentifier)
                Button("设置 ⌘,") { bridge.send(.openWindow(.settings)) }
                    .frame(maxWidth: .infinity)
                    .accessibilityIdentifier(vm.settingsButtonIdentifier)
            }
            .controlSize(.small)
            HStack {
                Button(vm.isQuietActive ? "✓ 勿扰 ⇧⌘D" : "勿扰 ⇧⌘D") {
                    bridge.send(.toggleQuiet(!vm.isQuietActive))
                }
                .buttonStyle(.plain)
                .focusEffectDisabled()
                .font(.system(size: 11))
                Spacer()
                Button("退出 ⌘Q") { onQuit() }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .font(.system(size: 11))
                    .accessibilityIdentifier(vm.quitButtonIdentifier)
            }
        }
    }

    private func phaseDotColor(for state: SuzuBellState) -> Color {
        switch state {
        case .quiet: return .secondary
        case .speaking: return .green
        case .pending: return .orange
        case .paused: return .yellow
        case .doNotDisturb: return .purple
        case .silentBulletin: return .teal
        }
    }
}
