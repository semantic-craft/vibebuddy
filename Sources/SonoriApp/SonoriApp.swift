import SwiftUI
import AppKit
import Darwin
import SonoriCore

@main struct SonoriApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var preferences = ShellPreferences.shared
    private let model: AppModel?
    private let startupError: String?
    private let lease: StoreLease?
    init() {
        do {
            let installationCheck = ProcessInfo.processInfo.arguments.contains("--installation-check")
            let grokAcceptance = ProcessInfo.processInfo.arguments.contains("--grok-audio-smoke")
            let isolated = VerificationRuntime.isolated
            let verification = try VerificationRuntime.session.get()
            let arguments = ProcessInfo.processInfo.arguments
            let hookPreview = arguments.contains("--hook-preview")
            // Hook preview must opt into all existing credential/preferences isolation.
            guard !hookPreview || arguments.contains("--ui-smoke-test") else { throw HookFailure.invalid }
            // QA/profiling only: run against a copy of real data without touching the live store.
            let dataOverride = arguments.firstIndex(of: "--data-directory").flatMap { arguments.indices.contains($0 + 1) ? URL(fileURLWithPath: arguments[$0 + 1], isDirectory: true) : nil }
            let directory = dataOverride ?? (verification?.directory ?? FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Sonori", isDirectory: true))
            if hookPreview {
                let temporary = FileManager.default.temporaryDirectory.resolvingSymlinksInPath().path + "/"
                guard dataOverride != nil, directory.resolvingSymlinksInPath().path.hasPrefix(temporary) else { throw HookFailure.invalid }
            }
            let acquiredLease: StoreLease
            if dataOverride == nil, let verification { acquiredLease = verification.storeLease }
            else { acquiredLease = try StoreLease(directory: directory) }
            let stateURL = directory.appendingPathComponent("state.json")
            // 0.7 kept history in SQLite; speakers, connections and settings come over once. A
            // failed import leaves the old files for the next launch and is shown in the status panel.
            let importNotice: String?
            do { importNotice = try LegacyInboxImport.run(directory: directory, state: stateURL) }
            catch { importNotice = "旧收件箱导入失败，本次从空状态启动，下次启动重试：\(error)" }
            let store = try InboxStore(url: stateURL)
            store.persistDelay = 2
            // Personas are files beside the state; isolated instances get the bundled set in their temp folder.
            PersonaLibrary.shared.configure(directory: directory.appendingPathComponent("personalities", isDirectory: true))
            if hookPreview { try store.update { $0.automatic = false; $0.paused = true } }
            AppDelegate.storeToFlush = store
            #if DEBUG || SONORI_DEVELOPMENT
            let voiceServices = grokAcceptance
                ? VoiceServices(credentials: DevelopmentVoiceCredentials(environment: ProcessInfo.processInfo.environment, fallback: MemoryVoiceCredentials()))
                : isolated ? VoiceServices(credentials: MemoryVoiceCredentials()) : VoiceServices()
            #else
            let voiceServices = isolated ? VoiceServices(credentials: MemoryVoiceCredentials()) : VoiceServices()
            #endif
            lease = acquiredLease
            let createdModel = AppModel(store: store, housekeeping: !hookPreview && !grokAcceptance && !installationCheck, voiceServices: voiceServices, sourceRoots: SourceRoots(home: isolated ? directory.appendingPathComponent("source-fixtures") : FileManager.default.homeDirectoryForCurrentUser,
                grokHome: isolated ? nil : ProcessInfo.processInfo.environment["GROK_HOME"].flatMap { $0.hasPrefix("/") ? URL(fileURLWithPath: $0) : nil }))
            // MetricKit is not subscribed in isolated instances; the sampler itself runs there too.
            let health = RuntimeHealthMonitor(store: store, subscribeMetricKit: !isolated)
            let dashboard = StatusDashboard(directory: directory, isolated: isolated, defaults: ShellPreferences.runtimeDefaults, writerOwned: true, health: health,
               storageNotice: importNotice) { [weak createdModel] in
                (createdModel?.store.snapshot.queue.count ?? 0, createdModel?.player.current != nil, createdModel?.manualDoNotDisturb == true || createdModel?.scheduledDoNotDisturb == true)
            }
            createdModel.statusDashboard = dashboard; dashboard.start(); AppDelegate.statusToStop = dashboard
            if !isolated || hookPreview {
                let port = arguments.firstIndex(of: "--hook-port").flatMap { arguments.indices.contains($0 + 1) ? UInt16(arguments[$0 + 1]) : nil } ?? 9876
                let token = arguments.firstIndex(of: "--hook-token-file").flatMap { arguments.indices.contains($0 + 1) ? URL(fileURLWithPath: arguments[$0 + 1]) : nil }
                createdModel.startHooks(directory: directory, preview: hookPreview, port: port, tokenFile: token)
            } else {
                // No listener here, so say so instead of leaving 「未启动」 unexplained (#311); hooks in the
                // fixture home still show as installed.
                createdModel.hookStatus = "隔离实例不接收本机 Hook；日常 Sonori 启动时自动监听"
                createdModel.refreshInstalledHooks()
            }
            model = createdModel; startupError = nil
            if isolated { AppDelegate.panelModel = createdModel }
        } catch {
            lease = nil; model = nil; startupError = "无法读取 Sonori 数据，已保留原文件，未创建空白覆盖。\n\(error)"
        }
    }
    var body: some Scene {
        MenuBarExtra(isInserted: $preferences.showMenuBar) {
            if let model { MenuBarPanel(model: model, store: model.store, player: model.player) }
            else { Text(startupError ?? "启动失败").padding(Theme.Space.lg) }
        } label: {
            if let model { MenuBarIcon(model: model, store: model.store, player: model.player) }
            else { Image(systemName: "exclamationmark.triangle") }
        }
        .menuBarExtraStyle(.window)
        Window("阵容", id: "lineup") {
            if let model { LineupView(model: model).background(WindowLifecycle()) }
            else { Text(startupError ?? "启动失败").padding(Theme.Space.lg).background(WindowLifecycle()) }
        }
        .defaultSize(width: Theme.Size.lineupWidth, height: Theme.Size.lineupHeight)
        .windowToolbarStyle(.unified)
        .commands {
            LineupCommands()
            CommandGroup(replacing: .appSettings) { OpenSettingsButton() }
            if let model { PlaybackCommands(model: model, player: model.player) }
            ShellWindowCommands(delegate: delegate)
        }
        Window("开始使用 Sonori", id: "onboarding") {
            if let model { OnboardingView(model: model, store: model.store, flow: model.onboarding, player: model.player) }
        }.windowResizability(.contentSize)
        Settings {
            if let model { ShellSettingsView(model: model).background(WindowLifecycle()) }
            else { Text(startupError ?? "启动失败").padding(Theme.Space.lg).background(WindowLifecycle()) }
        }
        .windowResizability(.contentSize)
        .windowToolbarStyle(.unified)
    }
}

@MainActor final class AppDelegate: NSObject, NSApplicationDelegate {
    private var shortcutMonitor: Any?
    private var verificationSignals: [DispatchSourceSignal] = []
    private var lifetimeTimer: Timer?
    private var sleepObserver: NSObjectProtocol?
    func applicationDidFinishLaunching(_ notification: Notification) {
        if VerificationRuntime.isolated {
            for number in [SIGTERM, SIGINT] {
                signal(number, SIG_IGN)
                let source = DispatchSource.makeSignalSource(signal: number, queue: .main)
                source.setEventHandler { Task { @MainActor in NSApp.terminate(nil) } }
                source.resume()
                verificationSignals.append(source)
            }
            endWhenLifetimeIsOver()
            // Tell a QA copy apart from the daily App at a glance.
            NSApp.dockTile.badgeLabel = "QA"
        }
        ShellPreferences.shared.refreshActivation()
        shortcutMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            ShellShortcutRouter.handle(event)
        }
        sleepObserver = Self.installSleepFlush()
    }
    private func endWhenLifetimeIsOver() {
        let lifetime = IsolatedLifetime(arguments: ProcessInfo.processInfo.arguments, launcher: getppid())
        let started = Date.now
        lifetimeTimer = Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { _ in
            MainActor.assumeIsolated {
                guard lifetime.isOver(elapsed: Date.now.timeIntervalSince(started), parent: getppid()) else { return }
                NSApp.terminate(nil)
                // Isolated data is temporary; never linger if termination is held up.
                DispatchQueue.main.asyncAfter(deadline: .now() + 10) { exit(0) }
            }
        }
    }
    static weak var storeToFlush: InboxStore?
    /// The model the QA menu-panel window renders (`--open-menu-panel`).
    static weak var panelModel: AppModel?
    private var menuPanelPreview: NSWindow?
    static weak var statusToStop: StatusDashboard?
    static var hooksToStop: HookListener?
    static weak var dshToStop: DSHFileReception?
    /// flush() before system sleep (#136); quit is covered by applicationWillTerminate.
    /// The center is injectable so tests can post the notification.
    @discardableResult static func installSleepFlush(center: NotificationCenter = NSWorkspace.shared.notificationCenter) -> NSObjectProtocol {
        center.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { storeToFlush?.flush() }
        }
    }
    func applicationWillTerminate(_ notification: Notification) {
        Self.hooksToStop?.stop()
        Self.dshToStop?.stop()
        Self.statusToStop?.stop()
        Self.storeToFlush?.flush()
        if let shortcutMonitor { NSEvent.removeMonitor(shortcutMonitor) }
        do { try VerificationRuntime.cleanup() }
        catch {
            FileHandle.standardError.write(Data("Verification cleanup failed; state retained for recovery.\n".utf8))
            exit(EXIT_FAILURE)
        }
    }
    private var reopenLineup: (() -> Void)?
    // QA/profiling: open the lineup once the scene registers its reopen action.
    private var pendingReopen = ProcessInfo.processInfo.arguments.contains("--open-lineup")
    func registerReopenAction(_ action: @escaping () -> Void) {
        guard reopenLineup == nil else { return }
        reopenLineup = action
        // QA/profiling: open the lineup in an already-settled app and log when it was asked for.
        let arguments = ProcessInfo.processInfo.arguments
        if let index = arguments.firstIndex(of: "--open-lineup-after"), arguments.indices.contains(index + 1), let delay = Double(arguments[index + 1]) {
            DispatchQueue.main.asyncAfter(deadline: .now() + delay) {
                FileHandle.standardError.write(Data("open_lineup_requested \(Date().timeIntervalSince1970)\n".utf8))
                action()
            }
        }
        // QA only: also open Settings so both window chromes can be captured.
        if arguments.contains("--open-settings") {
            Task { @MainActor in NSApp.sendAction(Selector(("showSettingsWindow:")), to: nil, from: nil) }
        }
        // QA only: the menu bar panel in a window, since the status item is out of reach of
        // accessibility-driven screenshots. Same view as the menu bar extra.
        if arguments.contains("--open-menu-panel"), let model = AppDelegate.panelModel {
            let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: Theme.Size.menuWidth, height: 600), styleMask: [.titled, .closable], backing: .buffered, defer: false)
            window.title = "菜单栏面板（QA）"; window.identifier = NSUserInterfaceItemIdentifier("menuPanelPreview")
            window.isReleasedWhenClosed = false; window.level = .floating
            window.contentView = NSHostingView(rootView: MenuBarPanel(model: model, store: model.store, player: model.player))
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { window.center(); window.makeKeyAndOrderFront(nil) }
            menuPanelPreview = window
        }
        if pendingReopen {
            pendingReopen = false
            // Avoid opening a window while SwiftUI is evaluating Commands.body.
            Task { @MainActor in action() }
        }
    }
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if let reopenLineup {
            DispatchQueue.main.async { reopenLineup() }
        } else { pendingReopen = true }
        return false
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }
}

struct VoiceEditor: View {
    @State var profile: AgentProfile
    @ObservedObject var model: AppModel
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        Form {
            Text("专属声音").font(Theme.Font.title)
            TextField("昵称", text: $profile.name)
            SonoriDisclosure("高级") {
                LabeledContent("原始身份", value: LineupCatalog.identityTooltip(profile.id)).textSelection(.enabled)
            }.accessibilityIdentifier(AXID.editor("identity"))
            if let selected = profile.catalogVoice {
                Text("当前音色：\(selected.name)（\(LineupCatalog.providerName(selected.provider))）").font(Theme.Font.body).foregroundStyle(Theme.Surface.caution)
                Button("改用系统音色") { if let voice = PlaybackController.defaultVoice { profile.catalogVoice = nil; profile.voice = voice } }
            }
            Picker("系统音色", selection: $profile.voice.voiceID) {
                ForEach(model.voiceDirectory.snapshot.systemVoices, id: \.voiceID) { voice in Text("\(voice.name) · \(voice.language)").tag(voice.voiceID) }
            }.onChange(of: profile.voice.voiceID) { _, value in
                if let voice = model.voiceDirectory.snapshot.systemVoices.first(where: { $0.voiceID == value }) { profile.voice.language = voice.language; profile.voice.provider = "system"; profile.voice.model = nil; profile.catalogVoice = nil }
            }
            Toggle("允许备用声音（先 Edge，再同语言系统声音）", isOn: $profile.voice.allowsFallback)
            Slider(value: $profile.voice.rate, in: 0.2...0.65) { Text("语速") }
            Slider(value: $profile.voice.volume, in: 0...1) { Text("音量") }
            Toggle("此说话者使用独立朗读偏好", isOn: Binding(get: { profile.reading != nil }, set: { enabled in
                profile.reading = enabled ? (model.store.inheritedReading(for: profile.id.source)) : nil
            }))
            if profile.reading != nil {
                Toggle("朗读摘要", isOn: Binding(get: { profile.reading?.summary ?? false }, set: { value in
                    var reading = profile.reading ?? ReadingSettings(); reading.summary = value; profile.reading = reading
                }))
                Picker("朗读语言", selection: Binding(get: { profile.reading?.language ?? .original }, set: { value in
                    var reading = profile.reading ?? ReadingSettings(); reading.language = value; profile.reading = reading
                })) {
                    ForEach(ReadingLanguage.allCases, id: \.self) { Text($0.label).tag($0) }
                }
            } else {
                Text("跟随平台或全局的默认朗读方案和语言。").font(Theme.Font.body)
            }
            if !(profile.reading ?? model.store.inheritedReading(for: profile.id.source)).language.accepts(profile.voice.binding(profile.catalogVoice).language, provider: profile.voice.binding(profile.catalogVoice).provider) {
                Text("目标语言与当前音色不兼容；请选择兼容音色，否则本次朗读会明确失败。").foregroundStyle(Theme.Surface.caution)
            }
            Text("摘要／翻译在播放时处理。未配置摘要服务时原语言摘要回退全文；翻译失败停止该条，不用错误语言朗读。已入队任务保留原设置。").font(Theme.Font.body)
            Toggle("自动朗读新回报", isOn: $profile.automatic)
            Text("系统语音可离线使用。云端密钥 在设置 › 声音服务商中配置。备用声音默认关闭；开启后历史会记录实际声音。").font(Theme.Font.body).foregroundStyle(.secondary)
            HStack {
                Button("试听示例") { var preview = profile; preview.overridesDefaults = true; model.player.preview(preview) }
                Button("停止试听") { if model.player.current == nil { model.player.skip() } }
                Spacer()
                Button("取消") { dismiss() }
                Button("保存") {
                    do { try model.voiceDirectory.ensureAvailable([LineupCatalog.voice(of: profile)]); profile.overridesDefaults = true; try model.store.save(profile); dismiss() } catch { model.notice = "声音档案保存失败：\(error)" }
                }.keyboardShortcut(.defaultAction)
            }
        }.font(Theme.Font.body).controlSize(.regular).modifier(AccessibleMotion()).buttonStyle(RegularButtonStyle()).padding(Theme.Space.xxl).frame(width: Theme.Size.editorWidth)
    }
}
