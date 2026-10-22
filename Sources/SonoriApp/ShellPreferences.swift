import AppKit
import SwiftUI
import SonoriCore

enum SettingsPanel: String, CaseIterable {
    case general, sources, voices, personas, announce, status
    var title: String { switch self { case .general: "通用"; case .voices: "声音与摘要"; case .personas: "人设"; case .announce: "播报"; case .sources: "平台"; case .status: "状态" } }
}

@MainActor final class ShellPreferences: ObservableObject {
    static let runtimeDefaults = VerificationRuntime.defaults
    static let shared = ShellPreferences(defaults: runtimeDefaults)
    private let defaults: UserDefaults
    private let currentActivationPolicy: () -> NSApplication.ActivationPolicy
    private let setActivationPolicy: (NSApplication.ActivationPolicy) -> Void
    private let hasVisibleWindows: () -> Bool
    @Published private var pinnedSpeakers: Set<String>
    func isPinned(_ identity: AgentIdentity) -> Bool { pinnedSpeakers.contains(identity.dragToken) }
    func setPinned(_ pinned: Bool, for identity: AgentIdentity) {
        if pinned { pinnedSpeakers.insert(identity.dragToken) } else { pinnedSpeakers.remove(identity.dragToken) }
        defaults.set(Array(pinnedSpeakers).sorted(), forKey: "lineupPinnedSpeakers")
    }
    @Published var sourceDetail: String?
    /// A speaker the menu asked the lineup to select; the lineup clears it once shown (#309).
    @Published var lineupFocus: AgentIdentity?
    @Published private var storedPanel: SettingsPanel
    @Published private var storedShowMenuBar: Bool
    var panel: SettingsPanel {
        get { storedPanel }
        set {
            guard storedPanel != newValue else { return }
            storedPanel = newValue
            defaults.set(newValue.rawValue, forKey: "settingsPanel")
        }
    }
    var showMenuBar: Bool {
        get { storedShowMenuBar }
        set {
            // Reject AppKit's same-value echo BEFORE @Published invalidates the scene graph.
            guard storedShowMenuBar != newValue else { return }
            storedShowMenuBar = newValue
            defaults.set(newValue, forKey: "showMenuBar")
            refreshActivation()
        }
    }
    init(defaults: UserDefaults,
         currentActivationPolicy: @escaping () -> NSApplication.ActivationPolicy = { NSApp?.activationPolicy() ?? .prohibited },
         setActivationPolicy: @escaping (NSApplication.ActivationPolicy) -> Void = { NSApp?.setActivationPolicy($0) },
         hasVisibleWindows: @escaping () -> Bool = { ShellWindowObserver.hasVisibleWindows }) {
        pinnedSpeakers = Set(defaults.stringArray(forKey: "lineupPinnedSpeakers") ?? [])
        self.defaults = defaults
        self.currentActivationPolicy = currentActivationPolicy
        self.setActivationPolicy = setActivationPolicy
        self.hasVisibleWindows = hasVisibleWindows
        let savedPanel = defaults.string(forKey: "settingsPanel") ?? ""
        storedPanel = savedPanel == "summary" ? .voices : SettingsPanel(rawValue: savedPanel) ?? .general
        storedShowMenuBar = defaults.object(forKey: "showMenuBar") as? Bool ?? true
    }
    func refreshActivation() {
        let target = Self.activationPolicy(showMenuBar: showMenuBar, hasWindows: hasVisibleWindows())
        guard currentActivationPolicy() != target else { return }
        setActivationPolicy(target)
    }
    static func activationPolicy(showMenuBar: Bool, hasWindows: Bool) -> NSApplication.ActivationPolicy {
        !showMenuBar || hasWindows ? .regular : .accessory
    }
}

struct OpenSettingsButton: View {
    @Environment(\.openSettings) private var openSettings
    var body: some View {
        Button("设置…") { ShellWindowOpener.settings(using: openSettings) }
            .keyboardShortcut(",")
    }
}

struct PlaybackCommands: Commands {
    @ObservedObject var model: AppModel
    @ObservedObject var player: PlaybackController
    var body: some Commands {
        CommandMenu("播放") {
            Button(player.isPaused ? "继续" : "暂停") { player.togglePause() }.keyboardShortcut(" ", modifiers: [.command, .shift])
            Button("跳过") { player.skip() }.keyboardShortcut(.rightArrow, modifiers: [.command, .shift])
            Toggle("勿扰", isOn: $model.manualDoNotDisturb).keyboardShortcut("d", modifiers: [.command, .shift])
            Divider()
            Button("清空待播") {
                guard player.pendingCount > 0, DestructiveConfirmation.clearPending(count: player.pendingCount).confirm() else { return }
                model.perform { try model.store.removePending(except: player.current?.id) }
            }
            Button("停止全部") { player.stopAll() }
        }
    }
}

struct SettingsWindowConfiguration: NSViewRepresentable {
    let title: String
    func makeNSView(context: Context) -> SettingsWindowView { SettingsWindowView() }
    func updateNSView(_ view: SettingsWindowView, context: Context) { view.panelTitle = title; view.configure() }
}
final class SettingsWindowView: NSView {
    var panelTitle = ""
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        NotificationCenter.default.removeObserver(self)
        if let window {
            NotificationCenter.default.addObserver(self, selector: #selector(configure), name: NSWindow.didBecomeKeyNotification, object: window)
        }
        configure()
    }
    @objc func configure() {
        window?.title = panelTitle
        window?.identifier = NSUserInterfaceItemIdentifier(AXID.settingsWindow)
        if window?.styleMask.contains(.resizable) == true { window?.styleMask.remove(.resizable) }
        window?.standardWindowButton(.zoomButton)?.isEnabled = false
        // The Settings scene defaults to the preference toolbar style (title row + separate
        // toolbar row), which misaligns with the sidebar. Use the lineup's unified style.
        if window?.toolbarStyle != .unified { window?.toolbarStyle = .unified }
        // Extend the native split view behind the unified titlebar while preserving
        // its safe area. Avoid a separate titlebar plate and detail-only separator.
        window?.styleMask.insert(.fullSizeContentView)
        window?.titlebarAppearsTransparent = true
        window?.titlebarSeparatorStyle = .none
    }
}


enum LineupSearchField: Hashable { case lineup, voice }
struct LineupActions {
    let search: () -> Void
}
struct LineupActionsKey: FocusedValueKey { typealias Value = LineupActions }
extension FocusedValues {
    var lineupActions: LineupActions? {
        get { self[LineupActionsKey.self] }
        set { self[LineupActionsKey.self] = newValue }
    }
}
struct LineupCommands: Commands {
    @FocusedValue(\.lineupActions) private var actions
    var body: some Commands {
        CommandGroup(after: .textEditing) {
            Button("搜索") { actions?.search() }.keyboardShortcut("f").disabled(actions == nil)
        }
    }
}

// Commands receives the scene environment even when the menu-bar item is hidden.
// Saving this non-published action does not invalidate SwiftUI's view graph.
struct ShellWindowCommands: Commands {
    let delegate: AppDelegate
    @Environment(\.openWindow) private var openWindow
    var body: some Commands {
        let _ = delegate.registerReopenAction { ShellWindowOpener.open(id: "lineup", using: openWindow) }
        CommandGroup(after: .windowArrangement) {
            OpenShellWindowButton(title: "阵容…", id: "lineup", key: "l")
        }
    }
}
