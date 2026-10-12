import AppKit
import SwiftUI

enum SettingsPanel: String, CaseIterable {
    case general, voices
    var title: String { self == .general ? "通用" : "声音服务商" }
}

@MainActor final class ShellPreferences: ObservableObject {
    static let shared = ShellPreferences(defaults: ProcessInfo.processInfo.arguments.contains("--ui-smoke-test") ? UserDefaults(suiteName: "SonoriUISmoke-\(ProcessInfo.processInfo.processIdentifier)")! : .standard)
    private let defaults: UserDefaults
    private let currentActivationPolicy: () -> NSApplication.ActivationPolicy
    private let setActivationPolicy: (NSApplication.ActivationPolicy) -> Void
    private let hasVisibleWindows: () -> Bool
    @Published var panel: SettingsPanel {
        didSet {
            guard oldValue != panel else { return }
            defaults.set(panel.rawValue, forKey: "settingsPanel")
        }
    }
    @Published var showMenuBar: Bool {
        didSet {
            // MenuBarExtra echoes its insertion state during AppKit policy changes.
            guard oldValue != showMenuBar else { return }
            defaults.set(showMenuBar, forKey: "showMenuBar")
            refreshActivation()
        }
    }
    init(defaults: UserDefaults,
         currentActivationPolicy: @escaping () -> NSApplication.ActivationPolicy = { NSApp?.activationPolicy() ?? .prohibited },
         setActivationPolicy: @escaping (NSApplication.ActivationPolicy) -> Void = { NSApp?.setActivationPolicy($0) },
         hasVisibleWindows: @escaping () -> Bool = { ShellWindowObserver.hasVisibleWindows }) {
        self.defaults = defaults
        self.currentActivationPolicy = currentActivationPolicy
        self.setActivationPolicy = setActivationPolicy
        self.hasVisibleWindows = hasVisibleWindows
        panel = SettingsPanel(rawValue: defaults.string(forKey: "settingsPanel") ?? "") ?? .general
        showMenuBar = defaults.object(forKey: "showMenuBar") as? Bool ?? true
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
        Button("设置…") { NSApp.setActivationPolicy(.regular); openSettings(); NSApp.activate(ignoringOtherApps: true) }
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
    override func viewDidMoveToWindow() { super.viewDidMoveToWindow(); configure() }
    func configure() {
        window?.title = panelTitle
        window?.identifier = NSUserInterfaceItemIdentifier("sonori-settings")
        window?.styleMask.remove(.resizable)
        window?.standardWindowButton(.zoomButton)?.isEnabled = false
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
