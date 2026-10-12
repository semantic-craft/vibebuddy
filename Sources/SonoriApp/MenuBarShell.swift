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

enum LineupTab: String, CaseIterable { case lineup, history }
struct LineupView: View {
    @State private var tab: LineupTab = .lineup
    @ObservedObject var model: AppModel
    var body: some View {
        Group {
            if tab == .lineup { LineupWall(model: model, store: model.store, player: model.player) }
            else { MainView(model: model, store: model.store) }
        }
        .tint(.blue)
        .toolbar {
            ToolbarItem(placement: .principal) {
                Picker("页面", selection: $tab) {
                    Text("阵容").tag(LineupTab.lineup)
                    Text("历史").tag(LineupTab.history)
                }.pickerStyle(.segmented).frame(width: 180).accessibilityIdentifier("lineup-tabs")
            }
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
                Label("声音服务商", systemImage: "waveform").tag(SettingsPanel.voices)
                Label("摘要", systemImage: "text.alignleft").tag(SettingsPanel.summary)
                Label("来源", systemImage: "tray.and.arrow.down").tag(SettingsPanel.sources)
            }.listStyle(.sidebar)
                .navigationSplitViewColumnWidth(170)
        } detail: {
            Group {
                switch preferences.panel {
                case .general:
                    Form {
                        Section {
                            Toggle("显示菜单栏图标", isOn: $preferences.showMenuBar)
                            Text("关闭后保留 Dock 图标；再次打开 Sonori 会显示阵容。").font(.caption).foregroundStyle(.secondary)
                            Toggle("显示顶部胶囊浮层", isOn: $showTopCapsule)
                        } header: { Text("外观") }
                        Section("播放") { GeneralPlaybackSettings(model: model, store: model.store) }
                        Section("启动") { LoginItemSettingsView(controller: model.loginItem) }
                    }.formStyle(.grouped)
                case .voices:
                    VoiceProviderSettingsView(services: model.voiceServices, store: model.store)
                case .summary:
                    TextServiceEditor(model: model, store: model.store)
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
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Text("Sonori").font(.headline)
                Spacer()
                let state = MenuBarState.resolve(isQuiet: model.manualDoNotDisturb || store.snapshot.isQuiet(at: .now), isSpeaking: player.isSpeaking)
                Label(state == .doNotDisturb ? "勿扰" : state == .speaking ? "播报中" : "安静", systemImage: state.symbol)
                    .font(.caption).foregroundStyle(.secondary)
            }
            if let job = player.current {
                VStack(alignment: .leading, spacing: 8) {
                    Label(job.name, systemImage: "waveform").font(.body.weight(.semibold))
                    Text(job.tier == .cue ? "提示音 · " + (job.chime ?? .bell).label : "\(PlaybackController.voices.first { $0.identifier == job.voice.voiceID }?.name ?? job.voice.voiceID) · \(job.voice.language)").font(.caption).foregroundStyle(.secondary)
                    Text(job.preparedText ?? job.text).lineLimit(2)
                }.frame(maxWidth: .infinity, alignment: .leading).padding(14)
                    .background(.tint.opacity(0.08), in: RoundedRectangle(cornerRadius: 10))
            } else { Text(player.status).font(.callout).foregroundStyle(.secondary) }
            HStack {
                Button { player.togglePause() } label: { Image(systemName: player.isPaused ? "play.fill" : "pause.fill") }
                    .accessibilityLabel(player.isPaused ? "继续" : "暂停").help(player.isPaused ? "继续" : "暂停")
                    .accessibilityIdentifier("panel-pause")
                Button { player.skip() } label: { Image(systemName: "forward.end.fill") }
                    .disabled(player.current == nil).accessibilityLabel("跳过").help("跳过").accessibilityIdentifier("panel-skip")
                Button { model.manualDoNotDisturb.toggle() } label: { Image(systemName: model.manualDoNotDisturb ? "moon.fill" : "moon") }
                    .accessibilityLabel("勿扰").accessibilityValue(model.manualDoNotDisturb ? "已开启" : "已关闭").help("勿扰").accessibilityIdentifier("panel-quiet")
            }
            Divider()
            if !store.snapshot.reports.isEmpty {
                Text("最近进展").font(.caption).foregroundStyle(.secondary)
            }
            ForEach(Array(store.snapshot.reports.sorted { $0.receivedAt > $1.receivedAt }.prefix(5))) { report in
                HStack(alignment: .top) {
                    Image(systemName: (report.tier ?? .milestone).symbol).accessibilityLabel((report.tier ?? .milestone).label)
                    VStack(alignment: .leading) {
                        Text(store.snapshot.agents.first { $0.id == report.agent }?.name ?? report.agent.stableAgentID).font(.callout.weight(.medium))
                        Text(report.title).lineLimit(1)
                        Text(report.receivedAt, style: .time).font(.caption2).foregroundStyle(.secondary)
                    }
                }
            }
            if store.snapshot.reports.isEmpty {
                PearlEmptyState(title: "等待第一条回报", symbol: "tray", detail: "在设置 › 来源中连接你选定的会话。\n普通完成响提示音，里程碑用声音朗读。")
            }
            if !store.snapshot.agents.isEmpty {
                HStack {
                    ForEach(Array(store.snapshot.agents.prefix(8))) { agent in
                        let connected = model.isConnected(agent)
                        Text(String(agent.name.prefix(1)))
                            .font(.caption.weight(.medium)).frame(width: 26, height: 26)
                            .background(.tint.opacity(0.08), in: RoundedRectangle(cornerRadius: 7))
                            .overlay(alignment: .bottomTrailing) { Circle().fill(connected ? Color.green : Color.gray).frame(width: 6, height: 6) }
                            .help("\(agent.name) · \(connected ? "来源已连接" : "来源未连接")")
                            .accessibilityLabel(agent.name).accessibilityValue(connected ? "来源已连接" : "来源未连接")
                    }
                }
            }
            Divider()
            HStack {
                OpenShellWindowButton(title: "阵容…", id: "lineup", key: "l")
                Text("⌘L").foregroundStyle(.secondary)
                Divider().frame(height: 14)
                OpenSettingsButton()
                Text("⌘,").foregroundStyle(.secondary)
                Spacer()
                Menu { Button("退出 Sonori") { NSApp.terminate(nil) } } label: { Image(systemName: "ellipsis") }
                    .menuStyle(.borderlessButton).frame(width: 24).accessibilityLabel("更多操作").accessibilityIdentifier("panel-more")
            }.font(.caption)
        }.padding(20).frame(width: 360).tint(.blue)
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
