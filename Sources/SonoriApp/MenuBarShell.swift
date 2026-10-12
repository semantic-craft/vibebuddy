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
    @Environment(\.openWindow) private var openWindow
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    var body: some View {
        let state = MenuBarState.resolve(isQuiet: model.manualDoNotDisturb || store.snapshot.isQuiet(at: .now), isSpeaking: player.isSpeaking)
        Image(systemName: state.symbol).accessibilityLabel(state == .doNotDisturb ? "Sonori 勿扰" : state == .speaking ? "Sonori 播报中" : "Sonori 安静")
            .task { await EdgeAudioAcceptance.run(model: model); await ShellSmokeAcceptance.run(model: model, openWindow: openWindow) }
    }
}

@MainActor enum ShellWindowOpener {
    static func open(id: String, using openWindow: OpenWindowAction) {
        NSApp.setActivationPolicy(.regular)
        openWindow(id: id)
        NSApp.activate(ignoringOtherApps: true)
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
        TabView {
            LineupWall(model: model, store: model.store, player: model.player)
                .tabItem { Text("阵容") }
            MainView(model: model, store: model.store, player: model.player).tabItem { Text("历史") }
        }.padding(8)
    }
}

struct ShellSettingsView: View {
    @ObservedObject var model: AppModel
    @AppStorage("showTopCapsule") private var showTopCapsule = true
    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            VStack(alignment: .leading, spacing: 16) {
                Button("通用") { model.showVoiceProviders = false }
                Button("声音服务商") { model.showVoiceProviders = true }
                Text("摘要 · 后续开放").foregroundStyle(.secondary)
                Text("来源 · 后续开放").foregroundStyle(.secondary)
                Spacer()
            }.padding().frame(width: 150)
            Divider()
            if model.showVoiceProviders {
                VoiceProviderSettingsView(services: model.voiceServices, store: model.store)
            } else {
                Form {
                    Toggle("显示顶部胶囊浮层", isOn: $showTopCapsule)
                    Text("现有来源和摘要配置保留在阵容 › 历史。").foregroundStyle(.secondary)
                }.padding(24).frame(maxWidth: .infinity)
            }
        }.frame(minWidth: 660, minHeight: 460)
            .onChange(of: showTopCapsule) { _, enabled in if !enabled { model.capsule.hide() } }
    }
}

struct MenuBarPanel: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Sonori").font(.headline)
            if let job = player.current {
                Text(job.name).font(.headline)
                Text("\(PlaybackController.voices.first { $0.identifier == job.voice.voiceID }?.name ?? job.voice.voiceID) · \(job.voice.language)").font(.caption).foregroundStyle(.secondary)
                Text(job.preparedText ?? job.text).lineLimit(2)
            } else { Text(player.status).foregroundStyle(.secondary) }
            HStack {
                Button(store.snapshot.paused ? "继续" : "暂停") { player.togglePause() }
                Button("跳过") { player.skip() }.disabled(player.current == nil)
                Toggle("勿扰", isOn: Binding(get: { model.manualDoNotDisturb }, set: { model.manualDoNotDisturb = $0 })).toggleStyle(.button)
            }
            Divider()
            Text("最近进展").font(.caption).foregroundStyle(.secondary)
            ForEach(Array(store.snapshot.reports.sorted { $0.receivedAt > $1.receivedAt }.prefix(5))) { report in
                HStack(alignment: .top) {
                    Image(systemName: "text.bubble")
                    VStack(alignment: .leading) {
                        Text(store.snapshot.agents.first { $0.id == report.agent }?.name ?? report.agent.stableAgentID).font(.caption).foregroundStyle(.secondary)
                        Text(report.title).lineLimit(1)
                    }
                }
            }
            if store.snapshot.reports.isEmpty { Text("暂无回报").foregroundStyle(.secondary) }
            if !store.snapshot.agents.isEmpty {
                HStack {
                    ForEach(Array(store.snapshot.agents.prefix(8))) { agent in
                        let connected = store.snapshot.connections.contains { connection in
                            connection.sessionID == agent.id.stableAgentID && connection.scope == agent.id.accountScope && model.sourceStatus[connection.path]?.hasPrefix("已连接") == true
                        }
                        Text(String(agent.name.prefix(1)))
                            .frame(width: 26, height: 26).background(.quaternary, in: Circle())
                            .overlay(alignment: .bottomTrailing) { Circle().fill(connected ? Color.green : Color.gray).frame(width: 6, height: 6) }
                            .help("\(agent.name) · \(connected ? "来源已连接" : "来源未连接")")
                    }
                }
            }
            Divider()
            OpenShellWindowButton(title: "阵容…", id: "lineup", key: "l")
            OpenShellWindowButton(title: "设置…", id: "preferences", key: ",")
            Button("退出 Sonori") { NSApp.terminate(nil) }
        }.padding(18).frame(width: 340)
    }
}

// Track only the two shell windows; MenuBarExtra and nonactivating panels do not count.
struct WindowLifecycle: NSViewRepresentable {
    func makeNSView(context: Context) -> ShellWindowObserver { ShellWindowObserver() }
    func updateNSView(_ nsView: ShellWindowObserver, context: Context) {}
}

@MainActor final class ShellWindowObserver: NSView {
    private static var windows = NSHashTable<NSWindow>.weakObjects()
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
        NSApp.setActivationPolicy(.regular)
    }
    @objc private func windowClosed(_ notification: Notification) {
        // willClose fires before isVisible becomes false. Keep weak membership so a
        // reused window is counted even when reopening does not make it main.
        let closing = notification.object as? NSWindow
        if !Self.windows.allObjects.contains(where: { $0 !== closing && ($0.isVisible || $0.isMiniaturized) }) {
            NSApp.setActivationPolicy(.accessory)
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
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        panel.ignoresMouseEvents = true
    }
    func show(name: String, text: String) {
        dismissal?.cancel()
        guard let screen = NSScreen.main else { return }
        let width = min(520, screen.visibleFrame.width - 32)
        panel.setFrame(NSRect(x: screen.visibleFrame.midX - width / 2, y: screen.visibleFrame.maxY - 80, width: width, height: 60), display: false)
        panel.contentView = NSHostingView(rootView:
            HStack(spacing: 10) {
                Image(systemName: "waveform")
                Text("\(name)：\(text)").lineLimit(2)
            }.padding(.horizontal, 18).frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(.regularMaterial, in: Capsule()))
        panel.orderFrontRegardless()
        dismissal = Task { [weak self] in
            try? await Task.sleep(for: .seconds(4))
            guard !Task.isCancelled else { return }
            self?.panel.orderOut(nil)
        }
    }
    func hide() { dismissal?.cancel(); panel.orderOut(nil) }
}

