import SwiftUI
import AppKit
import Combine
import SonoriCore

// Quiet mode takes precedence, including an in-flight report.
enum MenuBarState {
    case quiet, speaking, doNotDisturb
    static func resolve(isQuiet: Bool, isSpeaking: Bool) -> Self {
        isQuiet ? .doNotDisturb : isSpeaking ? .speaking : .quiet
    }
    var symbol: String {
        switch self { case .quiet: "speaker.wave.2"; case .speaking: "waveform"; case .doNotDisturb: "moon.fill" }
    }
}

struct MenuBarIcon: View {
    @Environment(\.openSettings) private var openSettings
    @Environment(\.openWindow) private var openWindow
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    var body: some View {
        let state = MenuBarState.resolve(isQuiet: model.manualDoNotDisturb || store.snapshot.isQuiet(at: .now), isSpeaking: player.isSpeaking)
        Image(systemName: state.symbol).accessibilityLabel(state == .doNotDisturb ? "Sonori 勿扰" : state == .speaking ? "Sonori 播报中" : "Sonori 安静")
            .task {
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
        request(id: "sonori-settings") { openSettings() }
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
            .tint(.blue)
            .toolbar {
                ToolbarItem(placement: .primaryAction) { HistoryButton(model: model) }
            }
    }
}

struct HistoryButton: View {
    @ObservedObject var model: AppModel
    @State private var showingHistory = false
    var menuItem = false
    var body: some View {
        Group {
            if menuItem {
                ShellMenuItem(title: "历史…") { showingHistory = true }
            } else {
                Button("历史…", systemImage: "clock") { showingHistory = true }
            }
        }
        .accessibilityIdentifier("history-open")
        .popover(isPresented: $showingHistory, arrowEdge: .leading) {
            VStack(spacing: 0) {
                HStack {
                    Text("最近 50 条").font(.headline)
                    Spacer()
                    Button("完成") { showingHistory = false }.keyboardShortcut(.cancelAction)
                }.padding()
                MainView(model: model, store: model.store)
            }.frame(width: 800, height: 600)
        }
    }
}

struct ShellSettingsView: View {
    @ObservedObject var model: AppModel
    @AppStorage("showTopCapsule", store: ShellPreferences.runtimeDefaults) private var showTopCapsule = true
    @ObservedObject private var preferences = ShellPreferences.shared
    var body: some View {
        NavigationSplitView {
            List(selection: $preferences.panel) {
                Label("通用", systemImage: "gearshape").tag(SettingsPanel.general)
                Label("来源", systemImage: "tray.and.arrow.down").tag(SettingsPanel.sources)
                Label("声音与摘要", systemImage: "waveform").tag(SettingsPanel.voices)
            }.listStyle(.sidebar)
                .navigationSplitViewColumnWidth(170)
        } detail: {
            Group {
                switch preferences.panel {
                case .general:
                    Form {
                        Section("播报") { GeneralPlaybackSettings(model: model, store: model.store) }
                        Section("胶囊") { Toggle("显示顶部胶囊", isOn: $showTopCapsule) }
                        LoginItemSettingsView(controller: model.loginItem)
                        Section {
                            DisclosureGroup("高级") {
                                Toggle("隐藏菜单栏图标", isOn: Binding(get: { !preferences.showMenuBar }, set: { preferences.showMenuBar = !$0 }))
                            }
                        } footer: { Text("隐藏菜单栏图标后，可从 Dock 打开 Sonori。") }
                    }.formStyle(.grouped)
                case .voices:
                    Form {
                        VoiceProviderSettingsView(services: model.voiceServices, store: model.store)
                        TextServiceEditor(model: model, store: model.store)
                    }.formStyle(.grouped)
                case .sources:
                    SourceSettingsView(model: model, store: model.store)
                }
            }
            .id(preferences.panel)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .navigationSplitViewStyle(.balanced)
        .frame(width: 820, height: 620).tint(.blue)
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
    @State private var actionNotice = ""
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                if let job = player.current,
                   let report = store.snapshot.reports.first(where: { $0.id == job.reportID }) {
                    PlatformBadge(source: report.agent.source)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(speakerName(report.agent)).fontWeight(.medium)
                        Text(report.title).font(.caption).foregroundStyle(.secondary)
                    }.lineLimit(1)
                    Spacer(minLength: 0)
                } else {
                    TimelineView(.periodic(from: .now, by: 60)) { context in
                        Text(model.manualDoNotDisturb ? "勿扰" : store.snapshot.isQuiet(at: context.date)
                             ? String(format: "勿扰到 %02d:00", store.snapshot.quietEnd) : "安静")
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                }
                Button { player.togglePause() } label: {
                    Image(systemName: player.isPaused ? "play.fill" : "pause.fill")
                }.accessibilityLabel(player.isPaused ? "继续" : "暂停")
                    .help(player.isPaused ? "继续" : "暂停").accessibilityIdentifier("panel-pause")
                Button { player.skip() } label: { Image(systemName: "forward.end.fill") }
                    .disabled(player.current == nil).accessibilityLabel("跳过").help("跳过")
                    .accessibilityIdentifier("panel-skip")
            }.buttonStyle(.borderless).padding(.horizontal, 6)
            Divider()
            if store.snapshot.reports.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    Text("连接平台，接收第一条回报。").foregroundStyle(.secondary)
                    Button("连接平台…", action: openSources)
                }.padding(6)
            } else {
                ForEach(Array(store.snapshot.reports.sorted { $0.receivedAt > $1.receivedAt }.prefix(6))) { report in
                    Button { model.perform { try store.enqueue(report.id) } } label: {
                        HStack(alignment: .top, spacing: 8) {
                            PlatformBadge(source: report.agent.source)
                            VStack(alignment: .leading, spacing: 3) {
                                HStack {
                                    Text(speakerName(report.agent)).fontWeight(.medium).lineLimit(1)
                                    Spacer(minLength: 4)
                                    Text(report.receivedAt, style: .relative).font(.caption2).foregroundStyle(.secondary)
                                }
                                Text(report.title).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                            }
                        }.frame(maxWidth: .infinity, alignment: .leading).padding(6).contentShape(Rectangle())
                    }.buttonStyle(.plain)
                        .help("重播：" + report.title)
                        .contextMenu {
                            Button("复制原文") {
                                NSPasteboard.general.clearContents()
                                NSPasteboard.general.setString(report.text, forType: .string)
                            }
                            Button("调整此说话者…") { ShellWindowOpener.open(id: "lineup", using: openWindow) }
                            Button("调整 \(PlatformInfo.info(for: report.agent.source).name) 默认…") {
                                ShellPreferences.shared.sourceDetail = report.agent.source
                                openSources()
                            }
                        }
                }
            }
            if player.pendingCount > 1 {
                HStack {
                    Text("还有 \(player.pendingCount) 条 ·")
                    Button("清空") { model.perform { try store.removePending(except: player.current?.id) } }
                }.font(.caption).padding(.horizontal, 6)
            }
            if !actionNotice.isEmpty { Text(actionNotice).font(.caption).foregroundStyle(.secondary).padding(.horizontal, 6) }
            Divider()
            VStack(spacing: 0) {
                ShellMenuItem(title: "勿扰", key: "d", modifiers: [.command, .shift], checked: model.manualDoNotDisturb, identifier: "panel-quiet") {
                    model.manualDoNotDisturb.toggle()
                }.accessibilityIdentifier("panel-quiet")
                HistoryButton(model: model, menuItem: true)
                ShellMenuItem(title: "阵容…", key: "l") { ShellWindowOpener.open(id: "lineup", using: openWindow) }
                ShellMenuItem(title: "设置…", key: ",") { ShellWindowOpener.settings(using: openSettings) }
                ShellMenuItem(title: "退出", key: "q", identifier: "panel-quit") { NSApp.terminate(nil) }.accessibilityIdentifier("panel-quit")
            }
        }.padding(10).frame(width: 300).tint(.blue)
            .onChange(of: model.notice) { _, notice in actionNotice = notice }
    }
    private func speakerName(_ identity: AgentIdentity) -> String {
        guard let profile = store.snapshot.agents.first(where: { $0.id == identity }) else { return "#" + identity.stableAgentID.suffix(6) }
        return LineupCatalog.displayName(of: profile, agents: store.snapshot.agents, reports: store.snapshot.reports)
    }
    private func openSources() {
        ShellPreferences.shared.panel = .sources
        ShellWindowOpener.settings(using: openSettings)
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
            HStack {
                Image(systemName: "checkmark").opacity(checked ? 1 : 0).accessibilityHidden(true)
                Text(title)
                Spacer()
            }.padding(.vertical, 5).padding(.horizontal, 6).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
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
    func show(name: String, text: String) {
        dismissal?.cancel()
        guard let screen = NSScreen.main else { return }
        let width = min(520, screen.visibleFrame.width - 32)
        panel.setFrame(NSRect(x: screen.visibleFrame.midX - width / 2, y: screen.visibleFrame.maxY - 80, width: width, height: 48), display: false)
        panel.contentView = NSHostingView(rootView: PearlCapsule(name: name, text: text, close: { [weak self] in self?.hide() }))
        panel.orderFrontRegardless()
        dismissal = Task { [weak self] in
            try? await Task.sleep(for: .seconds(4))
            guard !Task.isCancelled else { return }
            self?.panel.orderOut(nil)
        }
    }
    func hide() { dismissal?.cancel(); panel.orderOut(nil) }
}


private struct PearlCapsule: View {
    let name: String
    let text: String
    let close: () -> Void
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.colorSchemeContrast) private var contrast
    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "waveform").font(.title3).foregroundStyle(.blue).accessibilityHidden(true)
            (Text(name).fontWeight(.semibold) + Text("  " + text))
                .font(.callout).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
            Button(action: close) { Image(systemName: "xmark").font(.caption).frame(width: 28, height: 28) }
                .buttonStyle(.plain).accessibilityLabel("关闭播报提示")
        }.padding(.leading, 18).padding(.trailing, 10).frame(maxWidth: .infinity, maxHeight: .infinity)
            .background {
                if reduceTransparency { Capsule().fill(PearlAppearance.surface) }
                else { Capsule().fill(.regularMaterial) }
            }
            .overlay { Capsule().strokeBorder(Color.primary.opacity(contrast == .increased ? 0.5 : 0.12)) }
    }
}
