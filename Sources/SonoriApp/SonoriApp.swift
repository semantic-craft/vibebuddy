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
            let isolated = ProcessInfo.processInfo.arguments.contains("--ui-smoke-test") || ProcessInfo.processInfo.arguments.contains("--edge-audio-smoke") || ProcessInfo.processInfo.arguments.contains("--korean-audio-smoke")
            let directory = isolated ? FileManager.default.temporaryDirectory.appendingPathComponent("SonoriUISmoke-\(ProcessInfo.processInfo.processIdentifier)") : FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Sonori", isDirectory: true)
            let acquiredLease = try StoreLease(directory: directory)
            let store = try InboxStore(url: directory.appendingPathComponent("inbox-v1.json"))
            lease = acquiredLease; model = AppModel(store: store, startMonitoring: !isolated, voiceServices: isolated ? VoiceServices(credentials: MemoryVoiceCredentials()) : VoiceServices()); startupError = nil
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
            CommandGroup(after: .windowArrangement) { OpenShellWindowButton(title: "阵容…", id: "lineup", key: "l") }
        }
        Settings {
            if let model { ShellSettingsView(model: model).background(WindowLifecycle()) }
            else { Text(startupError ?? "启动失败").padding().background(WindowLifecycle()) }
        }
        .windowResizability(.contentSize)
    }
}

@MainActor final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        ShellPreferences.shared.refreshActivation()
    }
    var reopenLineup: () -> Void = {
        func invoke(_ menu: NSMenu?) -> Bool {
            guard let menu else { return false }
            for (index, item) in menu.items.enumerated() {
                if item.keyEquivalent == "l", item.keyEquivalentModifierMask == .command {
                    menu.performActionForItem(at: index); return true
                }
                if invoke(item.submenu) { return true }
            }
            return false
        }
        NSApp.setActivationPolicy(.regular)
        _ = invoke(NSApp.mainMenu)
        NSApp.activate(ignoringOtherApps: true)
    }
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        reopenLineup()
        return false
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }
}

struct MainView: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    @State private var selectedAgent: AgentIdentity?
    @State private var selectedReport: String?
    @State private var search = ""
    @State private var filter = "全部"
    @State private var editing: AgentProfile?
    @State private var showConnections = false
    var reports: [Report] {
        store.snapshot.reports.filter { report in
            (selectedAgent == nil || report.agent == selectedAgent) &&
            (filter != "未读" || !report.isRead) &&
            (filter != "未播放" || report.playback == .unplayed || report.playback == .skipped) &&
            (filter != "失败" || report.playback == .failed) &&
            (search.isEmpty || report.text.localizedCaseInsensitiveContains(search) || name(report.agent).localizedCaseInsensitiveContains(search))
        }.sorted { $0.receivedAt > $1.receivedAt }
    }
    func name(_ identity: AgentIdentity) -> String { store.snapshot.agents.first { $0.id == identity }?.name ?? identity.stableAgentID }
    var body: some View {
        VStack(spacing: 0) {
            NavigationSplitView {
                List(selection: $selectedAgent) {
                    Button("全部智能体") { selectedAgent = nil }
                    ForEach(store.snapshot.agents) { profile in
                        HStack {
                            Image(systemName: "waveform.circle")
                            Text(profile.name)
                            Spacer()
                            Text("\(store.snapshot.reports.filter { $0.agent == profile.id && !$0.isRead }.count)").foregroundStyle(.secondary)
                        }.tag(profile.id).contextMenu { Button("声音设置") { editing = profile } }
                    }
                }
                .navigationTitle("Sonori")
                .safeAreaInset(edge: .bottom) {
                    VStack(alignment: .leading) {
                        Text("Voices for Your Agents").font(.caption).foregroundStyle(.secondary)
                        Button("接入与设置", systemImage: "plus.circle") { showConnections = true }
                    }.padding()
                }
                .navigationSplitViewColumnWidth(min: 180, ideal: 210)
            } content: {
                VStack {
                    Picker("筛选", selection: $filter) { ForEach(["全部", "未读", "未播放", "失败"], id: \.self) { Text($0) } }.pickerStyle(.segmented).padding(.horizontal)
                    List(reports, selection: $selectedReport) { report in
                        VStack(alignment: .leading, spacing: 5) {
                            Text(name(report.agent)).font(.caption).foregroundStyle(.secondary)
                            Text(report.title).lineLimit(2).fontWeight(report.isRead ? .regular : .semibold)
                            HStack { Text(report.isRead ? "已读" : "未读"); Text(label(report.playback)); Spacer(); Text(report.receivedAt, style: .time) }.font(.caption2).foregroundStyle(.secondary)
                        }.padding(.vertical, 5).tag(report.id)
                    }
                    if store.snapshot.reports.isEmpty {
                        ContentUnavailableView {
                            Label("连接一个智能体", systemImage: "tray")
                        } description: { Text("从你选择的 Codex 会话接收真实回报。") } actions: { Button("连接 Codex") { model.connect() } }
                    }
                }
                .searchable(text: $search, prompt: "搜索智能体与回报")
                .navigationTitle("回报收件箱")
                .navigationSplitViewColumnWidth(min: 250, ideal: 330)
            } detail: {
                if let report = store.snapshot.reports.first(where: { $0.id == selectedReport }) {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 16) {
                            HStack { Text(name(report.agent)).font(.title2); Spacer(); Button("声音设置") { editing = store.snapshot.agents.first { $0.id == report.agent } } }
                            Text(report.sourceStatus).font(.caption).foregroundStyle(.secondary)
                            Text("来源时间 \(report.occurredAt.formatted()) · 接收时间 \(report.receivedAt.formatted())").font(.caption)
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
                            Text(report.text).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                        }.padding(24)
                    }
                } else { ContentUnavailableView("选择一条回报", systemImage: "text.bubble", description: Text("已读与已播放分别记录。")) }
            }
            Divider()
            HStack(spacing: 14) {
                Button(player.isPaused ? "继续" : "暂停", systemImage: player.isPaused ? "play.fill" : "pause.fill") { player.togglePause() }.keyboardShortcut(" ", modifiers: [.command])
                Button("跳过", systemImage: "forward.end.fill") { player.skip() }.disabled(player.current == nil)
                VStack(alignment: .leading) {
                    Text(player.current?.name ?? "Sonori").font(.headline)
                    Text(player.status).font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                Menu("待播 \(store.snapshot.queue.count)") {
                    ForEach(store.snapshot.queue) { job in Text("\(job.name) · \(String(job.text.prefix(35)))") }
                    Divider()
                    Button("清空待播") { model.perform { try store.removePending(except: player.current?.id) } }
                    Button("停止全部") { player.stopAll() }
                }
            }.padding()
            Text(model.notice).font(.caption).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading).padding([.horizontal, .bottom])
        }
        .frame(minWidth: 760, minHeight: 520)
        .sheet(item: $editing) { profile in VoiceEditor(profile: profile, model: model) }
        .sheet(isPresented: $showConnections) { ConnectionsView(model: model, store: store) }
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
            Toggle("朗读摘要", isOn: Binding(get: { profile.reading?.summary ?? false }, set: { value in
                var reading = profile.reading ?? ReadingSettings(); reading.summary = value; profile.reading = reading
            }))
            Picker("朗读语言", selection: Binding(get: { profile.reading?.language ?? .original }, set: { value in
                var reading = profile.reading ?? ReadingSettings(); reading.language = value; profile.reading = reading
            })) {
                ForEach(ReadingLanguage.allCases, id: \.self) { Text($0.label).tag($0) }
            }
            if !(profile.reading ?? ReadingSettings()).language.accepts(profile.voice.language) {
                Text("目标语言与当前音色不兼容；请选择兼容音色，否则本次朗读会明确失败。").foregroundStyle(.orange)
            }
            Text("摘要／翻译在播放时处理。未配置摘要服务时原语言摘要回退全文；翻译失败停止该条，不用错误语言播报。已入队任务保留原设置。").font(.caption)
            Toggle("自动播报新回报", isOn: $profile.automatic)
            Text("系统语音可离线使用。云端 Key 在设置 › 声音服务商中配置。备用声音默认关闭；开启后历史会记录实际声音。").font(.caption).foregroundStyle(.secondary)
            HStack {
                Button("试听示例") { model.player.preview(profile) }
                Button("停止试听") { if model.player.current == nil { model.player.skip() } }
                Spacer()
                Button("取消") { dismiss() }
                Button("保存") {
                    do { try model.store.save(profile); dismiss() } catch { model.notice = "声音档案保存失败：\(error)" }
                }.keyboardShortcut(.defaultAction)
            }
        }.padding(24).frame(width: 580)
    }
}

struct ConnectionsView: View {
    @State private var showTextService = false
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("接入与设置").font(.title2)
            Text("Codex：检测本地会话目录，选择一个 JSONL 会话确认读取。声音绑定原生会话 ID；不同会话分别设置。首次和离线补收仅进入收件箱。")
            Button("摘要与翻译服务…") { showTextService = true }
            Text(store.snapshot.textService == nil ? "文本服务未配置：默认保留原文" : "文本服务已配置：按 agent 的摘要与语言设置发送回报").font(.caption)
            Button("选择 Codex 会话…") { model.connect() }
            Button("选择 Antigravity CLI 会话…") { model.connect(source: "antigravity") }
            Button("选择 Yobiru 已认证回报…") { model.connect(source: "yobiru") }
            Button("选择 Bot 直接会话缓存…") { model.connect(source: "grok-bot-cache") }
            List(store.snapshot.connections) { connection in
                VStack(alignment: .leading) {
                    Text(connection.sessionID).font(.caption)
                    Text(model.sourceStatus[connection.path] ?? "等待读取").font(.caption)
                    HStack { Text(URL(fileURLWithPath: connection.path).lastPathComponent).lineLimit(1); Spacer(); Button("断开") { model.disconnect(connection) } }
                }
            }.frame(height: 150)
            Toggle("自动播报总开关", isOn: Binding(get: { store.snapshot.automatic }, set: { value in model.perform { try store.update { $0.automatic = value } } }))
            Toggle("勿扰时段", isOn: Binding(get: { store.snapshot.quietHoursEnabled }, set: { value in model.perform { try store.update { $0.quietHoursEnabled = value } } }))
            HStack {
                Picker("从", selection: Binding(get: { store.snapshot.quietStart }, set: { value in model.perform { try store.update { $0.quietStart = value } } })) { ForEach(0..<24) { Text("\($0):00").tag($0) } }
                Picker("到", selection: Binding(get: { store.snapshot.quietEnd }, set: { value in model.perform { try store.update { $0.quietEnd = value } } })) { ForEach(0..<24) { Text("\($0):00").tag($0) } }
            }
            Text("Antigravity 当前支持本地 CLI 会话；Bot 支持用户选定的 Grok 客户端直接会话缓存。Yobiru 可选只读接入现有收件记录，确认主机与发送 agent；不更改远端配对或 receiver 设置。数据仅保存在本机 Sonori 专属目录。全文朗读最多 11800 字符，超限不截断；摘要与译文保留原文供对照。").font(.caption).foregroundStyle(.secondary)
            Button("完成") { dismiss() }.frame(maxWidth: .infinity, alignment: .trailing)
        }.padding(24).frame(width: 640)
        .sheet(isPresented: $showTextService) { TextServiceEditor(model: model) }
    }
}
