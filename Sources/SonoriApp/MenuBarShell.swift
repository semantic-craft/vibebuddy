import SwiftUI
import AppKit
import Combine
import SonoriCore

// Quiet mode takes precedence, including an in-flight report.
enum MenuBarState {
    case quiet, speaking, doNotDisturb, pending, paused
    /// Paused with reports waiting outranks plain pending: it is the state that silently holds everything (#236).
    static func resolve(isQuiet: Bool, isSpeaking: Bool, hasPending: Bool = false, isPaused: Bool = false) -> Self {
        isQuiet ? .doNotDisturb : isSpeaking ? .speaking : isPaused && hasPending ? .paused : hasPending ? .pending : .quiet
    }
    var accessibilityText: String {
        switch self { case .quiet: "安静"; case .speaking: "正在朗读"; case .doNotDisturb: "勿扰"; case .pending: "等待播放"; case .paused: "已暂停" }
    }
}

struct MenuBarIcon: View {
    @Environment(\.openSettings) private var openSettings
    @Environment(\.openWindow) private var openWindow
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    var pendingCount: Int { player.pendingCount }
    var body: some View {
        let state = MenuBarState.resolve(isQuiet: model.manualDoNotDisturb || store.snapshot.isQuiet(at: .now), isSpeaking: player.isSpeaking, hasPending: pendingCount > 0, isPaused: player.isPaused)
        let pending = pendingCount
        let accessibilityValue = state.accessibilityText + (pending > 0 ? "，\(pending) 条待播放回报" : "")
        HStack(spacing: Theme.Size.menuStatusGap) {
            Image(nsImage: SuzuGlyph.image(for: state)).renderingMode(.template)
                .frame(width: Theme.Size.menuGlyph, height: Theme.Size.menuGlyph)
            if pending > 0 { Text("\(pending)").font(Theme.Font.menuCount) }
            if VerificationRuntime.isolated { Text("QA").font(Theme.Font.menuCount) }
        }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("打开 Sonori 菜单")
            .accessibilityIdentifier(AXID.menuIcon)
            .accessibilityValue(accessibilityValue)
            // SwiftUI puts only the label on the status bar item itself; VoiceOver reads the value from AppKit (#243).
            .onChange(of: accessibilityValue, initial: true) { _, value in StatusItemAccessibility.apply(label: "打开 Sonori 菜单", value: value) }
            .task {
                await SummaryAcceptance.run(model: model)
                if ProcessInfo.processInfo.arguments.contains(LiveChainAcceptance.flag) {
                    await LiveChainAcceptance.run()
                    return
                }
                if ProcessInfo.processInfo.arguments.contains(ListenSamples.flag) {
                    await ListenSamples.run()
                    return
                }
                if ProcessInfo.processInfo.arguments.contains("--style-audio-acceptance") {
                    await StyleAudioAcceptance.run(model: model)
                    return
                }
                if ProcessInfo.processInfo.arguments.contains("--grok-audio-smoke") {
                    await GrokAudioAcceptance.run(model: model)
                    return
                }
                if ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), ProcessInfo.processInfo.arguments.contains("--onboarding-preview") {
                    ShellWindowOpener.open(id: "onboarding", using: openWindow)
                } else if !ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), model.onboarding.claimAutomaticPresentation() {
                    ShellWindowOpener.open(id: "onboarding", using: openWindow)
                }
                await EdgeAudioAcceptance.run(model: model)
                if !ProcessInfo.processInfo.arguments.contains("--onboarding-preview") {
                    Task { await ShellSmokeAcceptance.run(model: model, openWindow: openWindow, openSettings: openSettings) }
                }
            }
    }
}

// Serialize policy, window creation and activation across main-queue turns.
// Keep the pending identity until activation completes, including synchronous callbacks.
@MainActor final class ShellWindowOpeningCoordinator {
    private var pending: Set<String> = []
    private let schedule: (@escaping @MainActor () -> Void) -> Void
    init(schedule: @escaping (@escaping @MainActor () -> Void) -> Void = { action in
        DispatchQueue.main.async { action() }
    }) { self.schedule = schedule }

    func open(id: String, prepare: @escaping () -> Void, focusExisting: @escaping () -> Bool,
              create: @escaping () -> Void, activate: @escaping () -> Void) {
        guard pending.insert(id).inserted else { return }
        schedule {
            prepare()
            self.schedule {
                if !focusExisting() { create() }
                self.schedule {
                    activate()
                    self.pending.remove(id)
                }
            }
        }
    }
}

@MainActor enum ShellWindowOpener {
    private static let coordinator = ShellWindowOpeningCoordinator()
    static func window(id: String) -> NSWindow? {
        NSApp.windows.first { $0.identifier?.rawValue == id || (id == "lineup" && $0.title == "阵容") }
    }
    static func open(id: String, using openWindow: OpenWindowAction) {
        request(id: id) { openWindow(id: id) }
    }
    static func settings(using openSettings: OpenSettingsAction) {
        request(id: AXID.settingsWindow) { openSettings() }
    }
    private static func request(id: String, create: @escaping () -> Void) {
        coordinator.open(id: id, prepare: {
            if NSApp.activationPolicy() != .regular { NSApp.setActivationPolicy(.regular) }
        }, focusExisting: {
            guard let window = window(id: id) else { return false }
            if window.isMiniaturized { window.deminiaturize(nil) }
            window.makeKeyAndOrderFront(nil)
            return true
        }, create: create, activate: { NSApp.activate(ignoringOtherApps: true) })
    }
}

struct OpenShellWindowButton: View {
    let title: String
    let id: String
    let key: KeyEquivalent
    @Environment(\.openWindow) private var openWindow
    var body: some View {
        Button(title) {
            ShellWindowOpener.open(id: id, using: openWindow)
        }.keyboardShortcut(key, modifiers: .command)
    }
}

struct LineupView: View {
    @ObservedObject var model: AppModel
    var body: some View {
        LineupWall(model: model, store: model.store, player: model.player)
            .tint(.accentColor)
    }
}

struct ShellSettingsView: View {
    @ObservedObject var model: AppModel
    @AppStorage("showTopCapsule", store: ShellPreferences.runtimeDefaults) private var showTopCapsule = true
    @ObservedObject private var preferences = ShellPreferences.shared
    var body: some View {
        NavigationSplitView {
            List(selection: $preferences.panel) {
                SonoriRow { Label("通用", systemImage: "gearshape") }.accessibilityIdentifier(AXID.settings("general")).tag(SettingsPanel.general)
                SonoriRow { Label("平台", systemImage: "tray.and.arrow.down") }.accessibilityIdentifier(AXID.settings("platforms")).tag(SettingsPanel.sources)
                SonoriRow { Label("声音与摘要", systemImage: "waveform") }.accessibilityIdentifier(AXID.settings("voices")).tag(SettingsPanel.voices)
                SonoriRow { Label("人设", systemImage: "theatermasks") }.accessibilityIdentifier(AXID.settings("personas")).tag(SettingsPanel.personas)
                SonoriRow { Label("播报", systemImage: "megaphone") }.accessibilityIdentifier(AXID.settings("announce")).tag(SettingsPanel.announce)
                SonoriRow { Label("状态", systemImage: "waveform.path.ecg") }.accessibilityIdentifier(AXID.settings("status")).tag(SettingsPanel.status)
            }.buttonStyle(RegularButtonStyle()).listStyle(.sidebar)
                .navigationSplitViewColumnWidth(Theme.Size.sidebar)
        } detail: {
            Group {
                switch preferences.panel {
                case .general:
                    Form {
                        Section("朗读") { GeneralPlaybackSettings(model: model, store: model.store) }
                        Section("胶囊") { Toggle("显示顶部胶囊", isOn: $showTopCapsule).accessibilityIdentifier(AXID.settings("capsule")).accessibilityValue(showTopCapsule ? "已开启" : "已关闭").hitArea() }
                        LoginItemSettingsView(controller: model.loginItem)
                        Section {
                            SonoriDisclosure("高级") {
                                Toggle("隐藏菜单栏图标", isOn: Binding(get: { !preferences.showMenuBar }, set: { preferences.showMenuBar = !$0 })).accessibilityIdentifier(AXID.settings("hideMenuBar")).accessibilityValue(preferences.showMenuBar ? "已关闭" : "已开启").hitArea()
                            }
                        } footer: { Text("隐藏菜单栏图标后，可从 Dock 打开 Sonori。") }
                    }.formStyle(.grouped)
                case .voices:
                    Form {
                        VoiceProviderSettingsView(services: model.voiceServices, store: model.store)
                        TextServiceEditor(model: model, store: model.store)
                    }.formStyle(.grouped)
                case .personas:
                    PersonaSettingsView(model: model, store: model.store)
                case .announce:
                    AnnounceSettingsView(model: model, store: model.store)
                case .sources:
                    SourceSettingsView(model: model, store: model.store)
                case .status:
                    if let dashboard = model.statusDashboard { StatusPanel(dashboard: dashboard) }
                    else { Text("状态观察未初始化") }
                }
            }
            .id(preferences.panel)
            .buttonStyle(RegularButtonStyle())
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .navigationTitle(preferences.panel.title)
        }
        .navigationSplitViewStyle(.balanced)
        // Bordered style stays on the columns so the system sidebar toggle keeps its toolbar look.
        .font(Theme.Font.body).controlSize(.regular).modifier(AccessibleMotion())
        .frame(width: Theme.Size.settingsWidth, height: Theme.Size.settingsHeight).tint(.accentColor)
        // Page changes replace the form immediately, including keyboard navigation.
        .transaction { transaction in
            transaction.animation = nil
            transaction.disablesAnimations = true
        }
        .background(SettingsWindowConfiguration(title: preferences.panel.title))
        .onChange(of: showTopCapsule) { _, enabled in if !enabled { model.capsule.hide() } }
    }
}

struct MenuBarPanel: View {
    @Environment(\.openWindow) private var openWindow
    @Environment(\.openSettings) private var openSettings
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    @ObservedObject private var library = PersonaLibrary.shared
    @State private var actionNotice = ""
    @State private var cursor = RecentCursor()
    @FocusState private var recentFocused: Bool
    static let recentCount = 3
    var body: some View {
        let recent = store.recentReports(Self.recentCount)
        let status = panelStatus(now: .now)
        VStack(alignment: .leading, spacing: Theme.Space.sm) {
            HStack {
                PhaseDot(indicator: player.phase.indicator)
                Text(status.headline).fontWeight(.semibold).accessibilityIdentifier(AXID.panelPhase).accessibilityLabel("朗读状态").accessibilityValue(status.accessibilityValue)
                Spacer()
                Text(player.pendingCount > 0 ? "待播 \(player.pendingCount) 条" : "没有待播").font(Theme.Font.meta).foregroundStyle(.secondary)
                    .accessibilityIdentifier(AXID.menuPending)
            }.padding(.horizontal, Theme.Space.sm)
                // First in the key-view loop and ring-less. The MenuBarExtra window ignores `defaultFocus`
                // and focuses the first focusable view, so the panel opened with keyboard focus, and its
                // ring, on 「暂停」, where a stray Space paused playback (#303).
                .focusable().focusEffectDisabled()
            NowPlayingStack(pending: player.pendingCount, key: player.current?.id.uuidString) { nowPlaying }
            if player.pendingCount > 1 || (player.isPaused && player.pendingCount > 0) {
                HStack(spacing: Theme.Space.xs) {
                    Text("还有 \(player.pendingCount) 条待播 ·")
                    Button("清空") {
                        guard DestructiveConfirmation.clearPending(count: player.pendingCount).confirm() else { return }
                        model.perform { try store.removePending(except: player.current?.id) }
                    }.buttonStyle(.link).foregroundStyle(Color.accentColor).accessibilityIdentifier(AXID.menuClearPending)
                }.font(Theme.Font.meta).foregroundStyle(.secondary).padding(.horizontal, Theme.Space.sm)
            }
            HStack {
                Text("全局人设").font(Theme.Font.meta).fontWeight(.semibold).foregroundStyle(.secondary)
                Spacer()
                Button("管理…") { ShellPreferences.shared.panel = .personas; ShellWindowOpener.settings(using: openSettings) }
                    .buttonStyle(.link).font(Theme.Font.meta).accessibilityIdentifier(AXID.menuPersonaManage)
            }.padding(.horizontal, Theme.Space.sm).padding(.top, Theme.Space.xs)
            PersonaChips(personas: library.catalog.personas, selection: store.snapshot.persona ?? "", firstTitle: "标准", identifier: AXID.menuPersonas) { id in
                model.perform { try store.setPersona(id.isEmpty ? nil : id) }
            }.padding(.horizontal, Theme.Space.sm)
            Divider()
            if store.snapshot.reports.isEmpty {
                // Every launch starts empty (reports are not kept), so the copy follows the platforms' standing.
                let empty = MenuEmptyState.resolve(model: model, store: store)
                EmptyState(title: empty.title, symbol: empty.symbol, detail: empty.detail, identifier: AXID.menuEmpty) {
                    Button(empty.action, action: openSources).accessibilityIdentifier(AXID.menuConnect)
                }
            } else {
                Text("最近播报").font(Theme.Font.meta).fontWeight(.semibold).foregroundStyle(.secondary).padding(.horizontal, Theme.Space.sm)
                // The row is the one replay target (#309); the container is its own element, so
                // its identifier stops spilling onto every row.
                VStack(spacing: Theme.Space.none) {
                    ForEach(recent) { report in
                        Button { replay(report.id) } label: {
                            SonoriRow {
                                PlatformBadge(source: report.agent.source, size: Theme.Size.tileInline)
                                VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                                    Text(speakerName(store.speaker(of: report.agent), fallback: report.agent)).fontWeight(.medium).lineLimit(1)
                                    Text(report.title).font(Theme.Font.meta).foregroundStyle(.secondary).lineLimit(1)
                                }
                                Spacer(minLength: Theme.Space.xs)
                                RelativeTimeLabel(date: report.receivedAt, identifier: AXID.child(AXID.report(report.id), "time")).font(Theme.Font.meta).foregroundStyle(.secondary)
                            }.frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                        }.buttonStyle(SonoriRowStyle(selected: recentFocused && cursor.resolved(in: recent.map(\.id)) == report.id))
                            .accessibilityElement(children: .combine)
                            .accessibilityLabel("重播 " + speakerName(store.speaker(of: report.agent), fallback: report.agent) + "：" + report.title)
                            .accessibilityIdentifier(AXID.report(report.id))
                            .help("重播：" + report.title)
                            .contextMenu {
                                Button("复制原文") {
                                    NSPasteboard.general.clearContents()
                                    NSPasteboard.general.setString(report.text, forType: .string)
                                }
                                Button("在阵容里调整 \(speakerName(store.speaker(of: report.agent), fallback: report.agent))…") {
                                    ShellPreferences.shared.lineupFocus = store.speaker(of: report.agent)
                                    ShellWindowOpener.open(id: "lineup", using: openWindow)
                                }
                                Button("\(Platform.display(report.agent.source).name) 的平台默认…") {
                                    ShellPreferences.shared.sourceDetail = report.agent.source
                                    openSources()
                                }
                            }
                    }
                }
                .accessibilityElement(children: .contain)
                // Arrow keys move a highlight kept by report id, so a new arrival does not shift it;
                // Return replays and ⌘C copies the highlighted report, like the row's own actions.
                .focusable().focused($recentFocused).focusEffectDisabled()
                .onMoveCommand { direction in
                    guard direction == .up || direction == .down else { return }
                    cursor.move(up: direction == .up, in: recent.map(\.id))
                }
                .onKeyPress(.return) {
                    guard let id = cursor.resolved(in: recent.map(\.id)) else { return .ignored }
                    replay(id); return .handled
                }
                .onCopyCommand {
                    guard let id = cursor.resolved(in: recent.map(\.id)), let report = recent.first(where: { $0.id == id }) else { return [] }
                    return [NSItemProvider(object: report.text as NSString)]
                }
                .accessibilityIdentifier(AXID.menuRecent)
            }
            if !actionNotice.isEmpty { Text(actionNotice).font(Theme.Font.body).foregroundStyle(.secondary).padding(.horizontal, Theme.Space.sm) }
            Divider()
            HStack(spacing: Theme.Space.sm) {
                Button("阵容 ⌘L") { ShellWindowOpener.open(id: "lineup", using: openWindow) }.keyboardShortcut("l")
                    .accessibilityLabel("打开阵容").accessibilityIdentifier(AXID.menuLineup).frame(maxWidth: .infinity)
                Button("设置 ⌘,") { ShellWindowOpener.settings(using: openSettings) }.keyboardShortcut(",")
                    .accessibilityLabel("打开设置").accessibilityIdentifier(AXID.menuSettings).frame(maxWidth: .infinity)
            }
            VStack(spacing: Theme.Space.none) {
                ShellMenuItem(title: "勿扰", key: "d", modifiers: [.command, .shift], checked: model.manualDoNotDisturb, identifier: AXID.panelQuiet) {
                    model.manualDoNotDisturb.toggle()
                }.accessibilityValue(model.quietMode.menuValue(now: .now))
                ShellMenuItem(title: "退出", key: "q", identifier: AXID.panelQuit) { NSApp.terminate(nil) }
            }
        }.font(Theme.Font.body).controlSize(.regular).modifier(AccessibleMotion()).buttonStyle(RegularButtonStyle()).padding(Theme.Space.md).frame(width: Theme.Size.menuWidth).tint(.accentColor)
            .onChange(of: model.notice) { _, notice in actionNotice = notice }
            // Not honoured by the MenuBarExtra window, which focuses the first focusable view instead
            // (the headline row); kept for hosts that do honour it, so arrow keys work from the start there.
            .defaultFocus($recentFocused, true)
    }
    /// The card: what is being read (speaker, persona · voice, text), else the resting state; then the three controls.
    @ViewBuilder private var nowPlaying: some View {
        VStack(alignment: .leading, spacing: Theme.Space.sm) {
            if let job = player.current, let report = store.snapshot.reports.first(where: { $0.id == job.reportID }) {
                HStack(spacing: Theme.Space.sm) {
                    PlatformBadge(source: report.agent.source)
                    VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                        Text(speakerName(store.speaker(of: report.agent), fallback: report.agent)).fontWeight(.semibold).lineLimit(1)
                        Text("\(library.catalog[job.voice.style]?.name ?? "标准") · \(job.catalogVoice?.name ?? LineupCatalog.voiceName(job.voice))").font(Theme.Font.meta).foregroundStyle(.secondary).lineLimit(1)
                    }
                    Spacer(minLength: Theme.Space.none)
                }.accessibilityElement(children: .combine).accessibilityValue(player.phase.accessibilityText)
                Text(job.phase == .started ? (job.preparedText ?? report.title) : report.title).font(Theme.Font.body).lineLimit(3)
                    .accessibilityIdentifier(AXID.menuNowPlayingText)
            } else {
                TimelineView(.periodic(from: .now, by: 60)) { context in
                    let status = panelStatus(now: context.date)
                    VStack(alignment: .leading, spacing: Theme.Space.sm) {
                        Text(status.line ?? "").foregroundStyle(.secondary).lineLimit(2).fixedSize(horizontal: false, vertical: true)
                            .accessibilityIdentifier(AXID.menuNowPlayingText)
                        // A failure names its report and offers the one thing to do about it (#307).
                        if let id = status.retryReportID {
                            Button("重试") { replay(id) }.accessibilityLabel("重试播放这条回报").accessibilityIdentifier(AXID.menuRetry)
                        }
                    }
                }
            }
            HStack(spacing: Theme.Space.sm) {
                Button(player.isPaused ? "继续" : "暂停") { player.togglePause() }
                    .accessibilityLabel(player.isPaused ? "继续朗读" : "暂停朗读").accessibilityValue(player.isPaused ? "已暂停" : "未暂停")
                    .accessibilityIdentifier(AXID.panelPause).frame(maxWidth: .infinity)
                Button("跳过") { player.skip() }.disabled(player.current == nil)
                    .accessibilityLabel("跳过当前回报").accessibilityIdentifier(AXID.panelSkip).frame(maxWidth: .infinity)
                TimelineView(.periodic(from: .now, by: Theme.Duration.relativeTimeRefresh)) { context in
                    let control = MuteControl.resolve(quiet: model.quietMode, now: context.date)
                    Button {
                        if case .timed = model.quietMode { model.endTemporaryMute() } else { model.muteTemporarily() }
                    } label: {
                        Text(control.title).lineLimit(1).minimumScaleFactor(0.85)
                    }
                    .disabled(!control.enabled).help(control.enabled ? "" : "勿扰中；在下方「勿扰」关闭")
                    .accessibilityLabel(control.accessibilityLabel).accessibilityValue(control.accessibilityValue)
                    .accessibilityIdentifier(AXID.panelMute).frame(maxWidth: .infinity).monospacedDigit()
                }
            }
        }
    }
    private func panelStatus(now: Date) -> PanelStatus {
        PanelStatus.resolve(reading: player.current != nil, phase: player.phase, failure: player.lastFailure, isPaused: player.isPaused,
                            pending: player.pendingCount, quiet: model.quietMode,
                            quietUntilHour: store.snapshot.isQuiet(at: now) ? store.snapshot.quietEnd : nil, now: now)
    }
    /// 「14:58」 for the timed mute; never negative.
    static func countdown(until: Date, now: Date) -> String {
        let remaining = max(0, Int(until.timeIntervalSince(now).rounded(.up)))
        return String(format: "%02d:%02d", remaining / 60, remaining % 60)
    }
    private func replay(_ id: String) { model.perform { try store.enqueue(id) } }
    private func speakerName(_ identity: AgentIdentity, fallback: AgentIdentity? = nil) -> String {
        if let profile = store.snapshot.agents.first(where: { $0.id == identity }) { return model.displayName(profile) }
        if let fallback, fallback != identity { return speakerName(fallback) }
        return store.historicalName(for: identity)
    }
    private func openSources() {
        ShellPreferences.shared.panel = .sources
        ShellWindowOpener.settings(using: openSettings)
    }
}

/// Keyboard highlight in the menu's recent list. It holds a report id, not an index,
/// so a report arriving at the top keeps Return and ⌘C on the one the user picked.
struct RecentCursor: Equatable {
    private(set) var id: String?
    /// The highlighted id while it is still listed; nil once it scrolled out of the recent six.
    func resolved(in ids: [String]) -> String? { id.flatMap { ids.contains($0) ? $0 : nil } }
    /// The first press lands on the newest report; later presses stop at either end.
    mutating func move(up: Bool, in ids: [String]) {
        guard let current = resolved(in: ids), let index = ids.firstIndex(of: current) else { id = ids.first; return }
        id = ids[up ? max(index - 1, 0) : min(index + 1, ids.count - 1)]
    }
}

/// The report being read as a card; queued reports peek out beneath it (up to two edges),
/// and a skipped card slides away while the next one takes its place.
private struct NowPlayingStack<Content: View>: View {
    let pending: Int
    let key: String?
    @ViewBuilder let content: Content
    private static var peek: CGFloat { Theme.Space.xs }
    var body: some View {
        let depth = min(pending, 2)
        content
            .padding(Theme.Space.sm)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background { card() }
            .id(key)
            .transition(.asymmetric(insertion: .opacity, removal: .move(edge: .trailing).combined(with: .opacity)))
            // Peeks are sized by the card itself, then shifted down and inset so only their edges show.
            .background {
                ZStack {
                    ForEach(Array((0..<depth).reversed()), id: \.self) { level in
                        let step = CGFloat(level + 1)
                        card()
                            .padding(.horizontal, Theme.Space.sm * step)
                            .offset(y: Self.peek * step)
                            .opacity(level == 0 ? 0.8 : 0.5)
                    }
                }
                .accessibilityHidden(true)
            }
            .padding(.bottom, Self.peek * CGFloat(depth))
            .animation(Theme.Motion.panel, value: key)
            .animation(Theme.Motion.normal, value: depth)
    }
    private func card() -> some View {
        RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous)
            .fill(Theme.Surface.card)
            .overlay {
                RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous)
                    .strokeBorder(Color.primary.opacity(Theme.Opacity.border), lineWidth: Theme.Size.stroke)
            }
    }
}

/// Native buttons register shortcuts with SwiftUI; the system menu owns their glyphs.
struct ShellMenuItem: View {
    let title: String
    var key = ""
    var modifiers: EventModifiers = .command
    var checked = false
    var identifier = ""
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            SonoriRow {
                Image(systemName: "checkmark").opacity(checked ? Theme.Opacity.visible : Theme.Opacity.hidden).accessibilityHidden(true)
                Text(title)
                Spacer()
            }.accessibilityElement(children: .combine)
        }
        .buttonStyle(SonoriRowStyle(selected: checked))
        .accessibilityLabel(title)
        .keyboardShortcut(key.first.map { KeyboardShortcut(KeyEquivalent($0), modifiers: modifiers) })
        .accessibilityIdentifier(identifier)
        .accessibilityValue(checked ? "已开启" : "")
    }
}

// Track only the two shell windows; MenuBarExtra and nonactivating panels do not count.
struct WindowLifecycle: NSViewRepresentable {
    func makeNSView(context: Context) -> ShellWindowObserver { ShellWindowObserver() }
    func updateNSView(_ nsView: ShellWindowObserver, context: Context) {}
}

@MainActor final class ShellWindowObserver: NSView {
    private static var windows = NSHashTable<NSWindow>.weakObjects()
    static var hasVisibleWindows: Bool { windows.allObjects.contains { $0.isVisible || $0.isMiniaturized } }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        NotificationCenter.default.removeObserver(self)
        guard let window else { return }
        Self.windows.add(window)
        NotificationCenter.default.addObserver(self, selector: #selector(windowClosed(_:)), name: NSWindow.willCloseNotification, object: window)
        NotificationCenter.default.addObserver(self, selector: #selector(windowShown(_:)), name: NSWindow.didBecomeMainNotification, object: window)
    }
    @objc private func windowShown(_ notification: Notification) {
        if let shown = notification.object as? NSWindow { Self.windows.add(shown) }
        if NSApp.activationPolicy() != .regular { NSApp.setActivationPolicy(.regular) }
    }
    @objc private func windowClosed(_ notification: Notification) {
        // willClose fires before isVisible becomes false. Keep weak membership so a
        // reused window is counted even when reopening does not make it main.
        let closing = notification.object as? NSWindow
        if !Self.windows.allObjects.contains(where: { $0 !== closing && ($0.isVisible || $0.isMiniaturized) }) {
            NSApp.setActivationPolicy(ShellPreferences.activationPolicy(showMenuBar: ShellPreferences.shared.showMenuBar, hasWindows: false))
        }
    }
}

@MainActor final class CapsulePanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}

@MainActor final class CapsuleController {
    let panel: CapsulePanel
    private var dismissal: Task<Void, Never>?
    init() {
        panel = CapsulePanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.level = .floating
        panel.collectionBehavior = [.moveToActiveSpace, .fullScreenNone]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        panel.ignoresMouseEvents = false
    }
    func show(name: String, text: String, source: String? = nil, player: PlaybackController? = nil) {
        dismissal?.cancel()
        guard let screen = NSScreen.main else { return }
        let width = min(Theme.Size.capsuleWidth, screen.visibleFrame.width - Theme.Size.row)
        panel.setFrame(NSRect(x: screen.visibleFrame.midX - width / 2, y: screen.visibleFrame.maxY - Theme.Size.capsuleTop, width: width, height: Theme.Size.capsuleHeight), display: false)
        panel.contentView = NSHostingView(rootView: PlaybackCapsule(name: name, text: text, source: source, player: player, close: { [weak self] in self?.hide() }))
        panel.orderFrontRegardless()
        dismissal = Task { [weak self] in
            try? await Task.sleep(for: .seconds(4))
            guard !Task.isCancelled else { return }
            self?.panel.orderOut(nil)
        }
    }
    func hide() { dismissal?.cancel(); panel.orderOut(nil) }
}


private struct PlaybackCapsule: View {
    let name: String
    let text: String
    var source: String?
    var player: PlaybackController?
    let close: () -> Void
    var body: some View { CapsuleBody(name: name, text: text, source: source, player: player, close: close) }
}

private struct CapsuleBody: View {
    let name: String
    let text: String
    var source: String?
    /// Optional so static previews and acceptance shells keep working without a coordinator.
    @ObservedObject private var phaseSource: PhaseSource
    let close: () -> Void
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var appeared = false
    init(name: String, text: String, source: String?, player: PlaybackController?, close: @escaping () -> Void) {
        self.name = name; self.text = text; self.source = source; self.close = close
        _phaseSource = ObservedObject(wrappedValue: PhaseSource(player))
    }
    var body: some View {
        HStack(spacing: Theme.Space.md) {
            if let phase = phaseSource.phase {
                PhaseDot(indicator: phase.indicator)
            }
            BrandTile(mark: source.map(BrandMark.platform) ?? BrandMark(path: nil, symbol: "waveform", tint: .accentColor), size: Theme.Size.tileInline)
            (Text(name).fontWeight(.semibold) + Text("  " + text))
                .font(Theme.Font.body).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
            if let phase = phaseSource.phase, phase.capsuleNote(now: .now) != nil {
                PhaseClock(phase: phase) { now in
                    Text(phase.capsuleNote(now: now) ?? "").font(Theme.Font.meta).monospacedDigit()
                        .foregroundStyle(phase.indicator.tint == .failure ? PhaseDot.color(.failure) : .secondary)
                }
            }
            IconButton(title: "关闭朗读提示", symbol: "xmark", identifier: AXID.capsuleClose, action: close)
        }.padding(.leading, Theme.Space.md).padding(.trailing, Theme.Space.md).frame(maxWidth: .infinity, maxHeight: .infinity)
            .accessibilityElement(children: .contain)
            .accessibilityValue(phaseSource.phase?.accessibilityText ?? "")
            .scaleEffect(appeared || reduceMotion ? 1 : Theme.Motion.capsuleEntryScale)
            .opacity(appeared || reduceMotion ? Theme.Opacity.visible : Theme.Opacity.hidden)
            .onAppear { withAnimation(Theme.Motion.or(Theme.Motion.capsuleSpring, reduce: reduceMotion)) { appeared = true } }
            .background {
                if reduceTransparency { RoundedRectangle(cornerRadius: Theme.Radius.xl, style: .continuous).fill(Theme.Surface.card) }
                else { RoundedRectangle(cornerRadius: Theme.Radius.xl, style: .continuous).fill(.regularMaterial) }
            }
            .overlay { RoundedRectangle(cornerRadius: Theme.Radius.xl, style: .continuous).strokeBorder(Color.primary.opacity(contrast == .increased ? Theme.Opacity.contrastBorder : Theme.Opacity.border)) }
    }
}

/// Republishes the coordinator's phase so the capsule can render with or without one.
@MainActor private final class PhaseSource: ObservableObject {
    @Published private(set) var phase: PlaybackPhase?
    private var subscription: AnyCancellable?
    init(_ player: PlaybackController?) {
        phase = player?.phase
        subscription = player?.$phase.sink { [weak self] in self?.phase = $0 }
    }
}

/// Re-renders once a second only while a phase counts down; otherwise renders once.
struct PhaseClock<Content: View>: View {
    let phase: PlaybackPhase
    @ViewBuilder let content: (Date) -> Content
    var body: some View {
        if phase.isCountingDown {
            TimelineView(.periodic(from: .now, by: Theme.Duration.relativeTimeRefresh)) { context in content(context.date) }
        } else { content(.now) }
    }
}

/// The menu bar item is an AppKit `NSStatusItem` SwiftUI creates for `MenuBarExtra`; its
/// accessibility value is set here so the paused／pending state is readable without opening
/// the panel (#243). Found the way MenuBarExtraAccess does: the status bar windows' private
/// `statusItem` property, read by key-value coding only on windows that have it.
enum StatusItemAccessibility {
    @MainActor static func apply(label: String, value: String) {
        for button in buttons() {
            button.setAccessibilityLabel(label)
            button.setAccessibilityValue(value)
            button.setAccessibilityHelp(value)
        }
    }
    @MainActor static func buttons() -> [NSStatusBarButton] {
        NSApp.windows.filter { $0.className.contains("NSStatusBarWindow") }.compactMap { window in
            guard window.responds(to: NSSelectorFromString("statusItem")) else { return nil }
            return (window.value(forKey: "statusItem") as? NSStatusItem)?.button
        }
    }
}
