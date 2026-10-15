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
            let store = try InboxStore(url: directory.appendingPathComponent("inbox-v1.json"))
            store.persistDelay = 2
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
            let createdModel = AppModel(store: store, startMonitoring: !hookPreview && !grokAcceptance && !installationCheck && (!isolated || ProcessInfo.processInfo.arguments.contains("--onboarding-preview")), voiceServices: voiceServices, sourceRoots: SourceRoots(home: isolated ? directory.appendingPathComponent("source-fixtures") : FileManager.default.homeDirectoryForCurrentUser))
            let dashboard = StatusDashboard(directory: directory, isolated: isolated, defaults: ShellPreferences.runtimeDefaults, writerOwned: true, localYobiru: { [weak createdModel] in
                guard let model = createdModel else { return (0,0,0) }
                let connections = model.store.snapshot.connections.filter { $0.kind == "yobiru" }
                return (connections.count, connections.filter { model.connectionState($0).isConnected }.count, connections.filter { model.connectionState($0).isFailed }.count)
            }) { [weak createdModel] in
                (createdModel?.store.snapshot.queue.count ?? 0, createdModel?.player.current != nil, createdModel?.manualDoNotDisturb == true || createdModel?.scheduledDoNotDisturb == true)
            }
            createdModel.statusDashboard = dashboard; dashboard.start(); AppDelegate.statusToStop = dashboard
            if !isolated || hookPreview {
                let port = arguments.firstIndex(of: "--hook-port").flatMap { arguments.indices.contains($0 + 1) ? UInt16(arguments[$0 + 1]) : nil } ?? 9876
                let token = arguments.firstIndex(of: "--hook-token-file").flatMap { arguments.indices.contains($0 + 1) ? URL(fileURLWithPath: arguments[$0 + 1]) : nil }
                createdModel.startHooks(directory: directory, preview: hookPreview, port: port, tokenFile: token)
            }
            model = createdModel; startupError = nil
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
    func applicationDidFinishLaunching(_ notification: Notification) {
        if VerificationRuntime.isolated {
            for number in [SIGTERM, SIGINT] {
                signal(number, SIG_IGN)
                let source = DispatchSource.makeSignalSource(signal: number, queue: .main)
                source.setEventHandler { Task { @MainActor in NSApp.terminate(nil) } }
                source.resume()
                verificationSignals.append(source)
            }
        }
        ShellPreferences.shared.refreshActivation()
        shortcutMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            ShellShortcutRouter.handle(event)
        }
    }
    static weak var storeToFlush: InboxStore?
    static weak var statusToStop: StatusDashboard?
    static var hooksToStop: HookListener?
    func applicationWillTerminate(_ notification: Notification) {
        Self.hooksToStop?.stop()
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

enum HistoryFilter: String, CaseIterable {
    case all = "全部", unread = "未读", unplayed = "未播放", failed = "失败"
}
struct MainView: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @State private var selectedPlatform: String?
    @State private var selectedReport: String?
    @State private var search = ""
    @State private var filter: HistoryFilter = .all
    @State private var editing: AgentProfile?
    var reports: [Report] {
        Array(store.snapshot.reports.sorted { $0.receivedAt > $1.receivedAt }.prefix(50)).filter { report in
            (selectedPlatform == nil || report.agent.source == selectedPlatform) &&
            (filter != .unread || !report.isRead) &&
            (filter != .unplayed || report.playback == .unplayed || report.playback == .skipped) &&
            (filter != .failed || report.playback == .failed) &&
            (search.isEmpty || report.text.localizedCaseInsensitiveContains(search) || name(report.agent).localizedCaseInsensitiveContains(search))
        }
    }
    func name(_ identity: AgentIdentity) -> String {
        guard let profile = store.snapshot.agents.first(where: { $0.id == identity }) else { return store.historicalName(for: identity) }
        return model.displayName(profile)
    }
    var body: some View {
        VStack(spacing: Theme.Space.none) {
            HStack {
                Text("未读 \(store.snapshot.reports.filter { !$0.isRead }.count) 条")
                    .foregroundStyle(.secondary).accessibilityIdentifier(AXID.history("unreadCount"))
                Spacer()
                Button("全部标为已读") { model.perform { try store.markAllRead() } }
                    .disabled(!store.snapshot.reports.contains { !$0.isRead })
                    .help("将所有已保存回报标为已读，包括当前筛选之外的回报。")
                    .accessibilityIdentifier(AXID.history("markAllRead")).hitArea()
            }.padding(.horizontal, Theme.Space.lg).padding(.bottom, Theme.Space.sm)
            NavigationSplitView {
                VStack {
                    TextField("搜索说话者与回报", text: $search).textFieldStyle(.roundedBorder).padding(.horizontal, Theme.Space.lg)
                    Picker("平台", selection: $selectedPlatform) {
                        Text("全部平台").tag(Optional<String>.none)
                        ForEach(Array(Set(store.snapshot.reports.map { $0.agent.source })).sorted(), id: \.self) { source in
                            Text(PlatformInfo.info(for: source).name).tag(Optional(source))
                        }
                    }.pickerStyle(.menu).padding(.horizontal, Theme.Space.lg).accessibilityIdentifier(AXID.historyPlatformFilter)
                    Picker("筛选", selection: $filter) { ForEach(HistoryFilter.allCases, id: \.self) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented).padding(.horizontal, Theme.Space.lg)
                    List(reports, selection: $selectedReport) { report in
                        VStack(alignment: .leading, spacing: Theme.Space.xs) {
                            HStack { PlatformBadge(source: report.agent.source); Text(name(report.agent)).font(Theme.Font.body) }
                            Text(report.title).lineLimit(2).fontWeight(report.isRead ? .regular : .semibold)
                            HStack { Text(report.isRead ? "已读" : "未读"); Text(label(report.playback)); Spacer(); RelativeTimeLabel(date: report.receivedAt, identifier: AXID.child(AXID.history(report.id), "time")).font(Theme.Font.meta) }.font(Theme.Font.body).foregroundStyle(.secondary)
                        }.padding(.vertical, Theme.Space.md).tag(report.id)
                            .accessibilityElement(children: .combine)
                            .accessibilityIdentifier(AXID.history(report.id))
                            .accessibilityValue((report.isRead ? "已读" : "未读") + "，" + label(report.playback))
                    }
                    .accessibilityIdentifier(AXID.historyReportList)
                    .overlay {
                        if reports.isEmpty {
                            EmptyState(title: store.snapshot.reports.isEmpty ? "等待第一条回报" : "没有匹配的回报", symbol: "tray", detail: store.snapshot.reports.isEmpty ? "在设置 › 平台中接入回报。" : "试试其他关键词或筛选条件。", identifier: AXID.historyEmpty) {
                                Button("清除筛选") { search = ""; selectedPlatform = nil; filter = .all }
                                    .accessibilityIdentifier(AXID.historyReset)
                            }
                        }
                    }
                }
                .onChange(of: selectedPlatform) { _, _ in selectedReport = nil }
                .navigationTitle("回报收件箱")
                .navigationSplitViewColumnWidth(min: Theme.Size.historySidebarMin, ideal: Theme.Size.historySidebarIdeal)
            } detail: {
                if let report = reports.first(where: { $0.id == selectedReport }) {
                    ScrollView {
                        VStack(alignment: .leading, spacing: Theme.Space.lg) {
                            HStack { Text(name(report.agent)).font(Theme.Font.title); Spacer(); Button("声音设置") { editing = store.snapshot.agents.first { $0.id == report.agent } } }
                            LabeledContent("平台", value: PlatformInfo.info(for: report.agent.source).name)
                            Text("来源时间 \(report.occurredAt == Date(timeIntervalSince1970: 0) ? "未提供" : report.occurredAt.formatted()) · 接收时间 \(report.receivedAt.formatted())").font(Theme.Font.body)
                            HStack {
                                Button(report.isRead ? "标为未读" : "标为已读") { model.perform { try store.markRead(report.id, !report.isRead) } }
                                Button(report.playback == .played ? "再次朗读" : "朗读回报") { model.perform { try store.enqueue(report.id) } }
                            }
                            if let fallback = report.voiceFallback { Text(fallback).foregroundStyle(.orange) }
                            if let failure = report.failure { Text(failure).foregroundStyle(.red) }
                            if let voice = report.actualVoice { Text("最近使用声音：\(LineupCatalog.providerName(voice.provider)) · \(LineupCatalog.voiceName(voice)) · \(LineupCatalog.languageLabel(voice.language))").font(Theme.Font.body).textSelection(.enabled) }
                            if let result = report.processed {
                                Text(result.settings.summary ? "生成摘要" : "全文译文").font(Theme.Font.headline)
                                Text("\(result.settings.language.label) · \(result.model) · \(result.createdAt.formatted())").font(Theme.Font.body).foregroundStyle(.secondary)
                                Text(result.text).textSelection(.enabled)
                                Text("模型生成内容，请与原文对照。").font(Theme.Font.body)
                            } else if let summary = report.summary { Text("摘要").font(Theme.Font.headline); Text(summary) }
                            if let failure = report.textFailure { Text(failure).foregroundStyle(.orange) }
                            Text("原文").font(Theme.Font.headline)
                            Text(report.text).textSelection(.enabled).lineSpacing(Theme.Space.xs).frame(maxWidth: .infinity, alignment: .leading)
                                .padding(Theme.Space.xl).background(Theme.Surface.card, in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
                        }.padding(Theme.Space.xxl).frame(maxWidth: Theme.Size.readingWidth, alignment: .leading).frame(maxWidth: .infinity, alignment: .leading)
                    }.background(Theme.Surface.canvas)
                } else { EmptyState(title: "选择一条回报", symbol: "text.bubble", detail: "在左侧查看进展、原文与摘要。已读与已播放分别记录。", identifier: AXID.historySelection) {
                    Button("查看最近回报") { selectedReport = reports.first?.id }
                        .disabled(reports.isEmpty).accessibilityIdentifier(AXID.historySelectFirst)
                } }
            }
        }
        .font(Theme.Font.body).controlSize(.regular).modifier(AccessibleMotion()).buttonStyle(RegularButtonStyle())
        .frame(minWidth: Theme.Size.historyMinWidth, minHeight: Theme.Size.historyMinHeight)
        .sheet(item: $editing) { profile in VoiceEditor(profile: model.store.resolvedProfile(profile), model: model) }
    }
    private func label(_ state: PlaybackState) -> String {
        switch state { case .unplayed: "未播"; case .queued: "排队"; case .playing: "播放中"; case .played: "已播"; case .skipped: "已跳过"; case .failed: "失败" }
    }
}

struct VoiceEditor: View {
    @State var profile: AgentProfile
    @ObservedObject var model: AppModel
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        Form {
            Text("专属声音").font(Theme.Font.title)
            TextField("昵称", text: $profile.name)
            DisclosureGroup("高级") {
                LabeledContent("原始身份", value: LineupCatalog.identityTooltip(profile.id)).textSelection(.enabled)
            }.accessibilityIdentifier(AXID.editor("identity"))
            if let selected = profile.catalogVoice {
                Text("当前音色：\(selected.name) · \(LineupCatalog.providerName(selected.provider))").font(Theme.Font.body).foregroundStyle(.orange)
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
                Text("目标语言与当前音色不兼容；请选择兼容音色，否则本次朗读会明确失败。").foregroundStyle(.orange)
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
