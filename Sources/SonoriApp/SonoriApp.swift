import SwiftUI
import AppKit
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
            let isolated = grokAcceptance || installationCheck || ProcessInfo.processInfo.arguments.contains("--ui-smoke-test") || ProcessInfo.processInfo.arguments.contains("--edge-audio-smoke") || ProcessInfo.processInfo.arguments.contains("--korean-audio-smoke")
            let directory = isolated ? FileManager.default.temporaryDirectory.appendingPathComponent("SonoriUISmoke-\(ProcessInfo.processInfo.processIdentifier)") : FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Sonori", isDirectory: true)
            let acquiredLease = try StoreLease(directory: directory)
            let store = try InboxStore(url: directory.appendingPathComponent("inbox-v1.json"))
            let voiceServices = grokAcceptance
                ? VoiceServices(credentials: DevelopmentVoiceCredentials(environment: ProcessInfo.processInfo.environment, fallback: MemoryVoiceCredentials()))
                : isolated ? VoiceServices(credentials: MemoryVoiceCredentials()) : VoiceServices()
            lease = acquiredLease; model = AppModel(store: store, startMonitoring: !grokAcceptance && !installationCheck && (!isolated || ProcessInfo.processInfo.arguments.contains("--onboarding-preview")), voiceServices: voiceServices, sourceRoots: SourceRoots(home: isolated ? directory.appendingPathComponent("source-fixtures") : FileManager.default.homeDirectoryForCurrentUser)); startupError = nil
        } catch {
            lease = nil; model = nil; startupError = "无法读取 Sonori 数据，已保留原文件，未创建空白覆盖。\n\(error)"
        }
    }
    var body: some Scene {
        MenuBarExtra(isInserted: $preferences.showMenuBar) {
            if let model { MenuBarPanel(model: model, store: model.store, player: model.player) }
            else { Text(startupError ?? "启动失败").padding() }
        } label: {
            if let model { MenuBarIcon(model: model, store: model.store, player: model.player) }
            else { Image(systemName: "exclamationmark.triangle") }
        }
        .menuBarExtraStyle(.window)
        Window("阵容", id: "lineup") {
            if let model { LineupView(model: model).background(WindowLifecycle()) }
            else { Text(startupError ?? "启动失败").padding().background(WindowLifecycle()) }
        }
        .defaultSize(width: 1180, height: 740)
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
            else { Text(startupError ?? "启动失败").padding().background(WindowLifecycle()) }
        }
        .windowResizability(.contentSize)
    }
}

@MainActor final class AppDelegate: NSObject, NSApplicationDelegate {
    private var shortcutMonitor: Any?
    func applicationDidFinishLaunching(_ notification: Notification) {
        ShellPreferences.shared.refreshActivation()
        shortcutMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            ShellShortcutRouter.handle(event)
        }
    }
    func applicationWillTerminate(_ notification: Notification) {
        if let shortcutMonitor { NSEvent.removeMonitor(shortcutMonitor) }
    }
    private var reopenLineup: (() -> Void)?
    private var pendingReopen = false
    func registerReopenAction(_ action: @escaping () -> Void) {
        guard reopenLineup == nil else { return }
        reopenLineup = action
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
        guard let profile = store.snapshot.agents.first(where: { $0.id == identity }) else { return "#" + identity.stableAgentID.suffix(6) }
        return LineupCatalog.displayName(of: profile, agents: store.snapshot.agents, reports: store.snapshot.reports)
    }
    var body: some View {
        VStack(spacing: 0) {
            NavigationSplitView {
                VStack {
                    TextField("搜索说话者与回报", text: $search).textFieldStyle(.roundedBorder).padding(.horizontal)
                    Picker("平台", selection: $selectedPlatform) {
                        Text("全部平台").tag(Optional<String>.none)
                        ForEach(Array(Set(store.snapshot.reports.map { $0.agent.source })).sorted(), id: \.self) { source in
                            Text(PlatformInfo.info(for: source).name).tag(Optional(source))
                        }
                    }.pickerStyle(.menu).padding(.horizontal).accessibilityIdentifier("history-platform-filter")
                    Picker("筛选", selection: $filter) { ForEach(HistoryFilter.allCases, id: \.self) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented).padding(.horizontal)
                    List(reports, selection: $selectedReport) { report in
                        VStack(alignment: .leading, spacing: 5) {
                            HStack { PlatformBadge(source: report.agent.source); Text(name(report.agent)).font(.caption) }
                            Text(report.title).lineLimit(2).fontWeight(report.isRead ? .regular : .semibold)
                            HStack { Text(report.isRead ? "已读" : "未读"); Text(label(report.playback)); Spacer(); Text(report.receivedAt, style: .time) }.font(.caption2).foregroundStyle(.secondary)
                        }.padding(.vertical, 10).tag(report.id)
                    }
                    .accessibilityIdentifier("history-report-list")
                    .overlay {
                        if reports.isEmpty {
                            PearlEmptyState(title: store.snapshot.reports.isEmpty ? "等待第一条回报" : "没有匹配的回报", symbol: "tray", detail: store.snapshot.reports.isEmpty ? "在设置 › 来源中发现并确认会话。" : "试试其他关键词或筛选条件。")
                                .allowsHitTesting(false)
                        }
                    }
                }
                .onChange(of: selectedPlatform) { _, _ in selectedReport = nil }
                .navigationTitle("回报收件箱")
                .navigationSplitViewColumnWidth(min: 250, ideal: 330)
            } detail: {
                if let report = reports.first(where: { $0.id == selectedReport }) {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 16) {
                            HStack { Text(name(report.agent)).font(.title2); Spacer(); Button("声音设置") { editing = store.snapshot.agents.first { $0.id == report.agent } } }
                            Text(report.sourceStatus).font(.caption).foregroundStyle(.secondary)
                            Text("来源时间 \(report.occurredAt == Date(timeIntervalSince1970: 0) ? "未提供" : report.occurredAt.formatted()) · 接收时间 \(report.receivedAt.formatted())").font(.caption)
                            HStack {
                                Button(report.isRead ? "标为未读" : "标为已读") { model.perform { try store.markRead(report.id, !report.isRead) } }
                                Button(report.playback == .played ? "重新排队朗读" : "加入播放队列") { model.perform { try store.enqueue(report.id) } }
                            }
                            if let fallback = report.voiceFallback { Text(fallback).foregroundStyle(.orange) }
                            if let failure = report.failure { Text(failure).foregroundStyle(.red) }
                            if let voice = report.actualVoice { Text("最近实际声音：\(voice.provider) · \(PlaybackController.voices.first { $0.identifier == voice.voiceID }?.name ?? voice.voiceID) · \(voice.language)").font(.caption).textSelection(.enabled) }
                            if let result = report.processed {
                                Text(result.settings.summary ? "生成摘要" : "全文译文").font(.headline)
                                Text("\(result.settings.language.label) · \(result.model) · \(result.createdAt.formatted())").font(.caption).foregroundStyle(.secondary)
                                Text(result.text).textSelection(.enabled)
                                Text("模型生成内容，请与原文对照。").font(.caption)
                            } else if let summary = report.summary { Text("摘要").font(.headline); Text(summary) }
                            if let failure = report.textFailure { Text(failure).foregroundStyle(.orange) }
                            Text("原文").font(.headline)
                            Text(report.text).textSelection(.enabled).lineSpacing(5).frame(maxWidth: .infinity, alignment: .leading)
                                .padding(20).pearlCard()
                        }.padding(28).frame(maxWidth: 860, alignment: .leading).frame(maxWidth: .infinity, alignment: .leading)
                    }.background(PearlAppearance.canvas)
                } else { PearlEmptyState(title: "选择一条回报", symbol: "text.bubble", detail: "在左侧查看进展、原文与摘要。已读与已播放分别记录。") }
            }
        }
        .frame(minWidth: 760, minHeight: 520)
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
            Text("专属声音").font(.title2)
            TextField("昵称", text: $profile.name)
            Text("\(profile.id.source) · \(profile.id.stableAgentID)").font(.caption).textSelection(.enabled)
            if let selected = profile.catalogVoice {
                Text("阵容目录绑定：\(selected.name) · \(selected.provider)").font(.caption).foregroundStyle(.orange)
                Button("改用系统音色") { if let voice = PlaybackController.defaultVoice { profile.catalogVoice = nil; profile.voice = voice } }
            }
            Picker("系统音色", selection: $profile.voice.voiceID) {
                ForEach(PlaybackController.voices, id: \.identifier) { voice in Text("\(voice.name) · \(voice.language)").tag(voice.identifier) }
            }.onChange(of: profile.voice.voiceID) { _, value in
                if let voice = PlaybackController.voices.first(where: { $0.identifier == value }) { profile.voice.language = voice.language; profile.voice.provider = "system"; profile.voice.model = nil; profile.catalogVoice = nil }
            }
            Toggle("允许备用声音（先 Edge，再同语言系统声音）", isOn: $profile.voice.allowsFallback)
            Slider(value: $profile.voice.rate, in: 0.2...0.65) { Text("语速") }
            Slider(value: $profile.voice.volume, in: 0...1) { Text("音量") }
            Toggle("此 bot 使用独立朗读偏好", isOn: Binding(get: { profile.reading != nil }, set: { enabled in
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
                Text("跟随平台或全局的默认朗读方案和语言。").font(.caption)
            }
            if !(profile.reading ?? model.store.inheritedReading(for: profile.id.source)).language.accepts(profile.voice.language) {
                Text("目标语言与当前音色不兼容；请选择兼容音色，否则本次朗读会明确失败。").foregroundStyle(.orange)
            }
            Text("摘要／翻译在播放时处理。未配置摘要服务时原语言摘要回退全文；翻译失败停止该条，不用错误语言播报。已入队任务保留原设置。").font(.caption)
            Toggle("自动播报新回报", isOn: $profile.automatic)
            Text("系统语音可离线使用。云端 Key 在设置 › 声音服务商中配置。备用声音默认关闭；开启后历史会记录实际声音。").font(.caption).foregroundStyle(.secondary)
            HStack {
                Button("试听示例") { var preview = profile; preview.overridesDefaults = true; model.player.preview(preview) }
                Button("停止试听") { if model.player.current == nil { model.player.skip() } }
                Spacer()
                Button("取消") { dismiss() }
                Button("保存") {
                    do { profile.overridesDefaults = true; try model.store.save(profile); dismiss() } catch { model.notice = "声音档案保存失败：\(error)" }
                }.keyboardShortcut(.defaultAction)
            }
        }.padding(24).frame(width: 580)
    }
}
