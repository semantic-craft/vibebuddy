import SwiftUI
import SonoriCore
import SonoriAudio

struct SourceSettingsView: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject private var preferences = ShellPreferences.shared
    var body: some View {
        Group {
            if let source = preferences.sourceDetail {
                PlatformSettingsDetail(platform: Platform.display(source), model: model, store: store)
            } else {
                Form {
                    Section("本机 Hook 接收") {
                        Text(model.hookStatus).accessibilityIdentifier("sonori.hooks.status")
                        Text("安装命令见 scripts/sonori-hooks.py；安装不代表已收到回报。")
                            .font(Theme.Font.meta).foregroundStyle(.secondary)
                    }
                    ForEach(Platform.all) { platform in
                        HStack {
                            Button { preferences.sourceDetail = platform.id } label: {
                                SonoriRow {
                                    PlatformBadge(source: platform.id)
                                    VStack(alignment: .leading, spacing: Theme.Space.xs) {
                                        Text(platform.name)
                                        PlatformConnectionStatus(platform: platform, model: model, store: store)
                                            .font(Theme.Font.body).foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                    Image(systemName: "chevron.right").foregroundStyle(.secondary)
                                }.contentShape(Rectangle())
                            }.buttonStyle(SonoriRowStyle()).accessibilityIdentifier(AXID.sourceDetail(platform.id)).accessibilityLabel("打开 " + platform.name + " 详情").accessibilityElement(children: .combine)
                                .accessibilityHint("打开平台详情")
                            Toggle(platform.name, isOn: Binding(get: { model.sourceEnabled(platform.id) }, set: { model.setPlatformEnabled(platform.id, $0) }))
                                .labelsHidden().toggleStyle(.switch)
                                .accessibilityIdentifier(AXID.sourceToggle(platform.id))
                                .accessibilityLabel("接收 " + platform.name).accessibilityValue(model.sourceEnabled(platform.id) ? "已开启" : "已关闭").hitArea()
                                // The switch style reports AXPress without toggling, so VoiceOver could not change it (#168).
                                .accessibilityAction { model.setPlatformEnabled(platform.id, !model.sourceEnabled(platform.id)) }
                        }.padding(.vertical, Theme.Space.sm)
                    }
                }.formStyle(.grouped)
            }
        }.accessibilityIdentifier(AXID.sourceSettings)
    }
}

private struct PlatformConnectionStatus: View {
    let platform: Platform
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    private var status: (text: String, symbol: String) {
        if platform.transport == .hook {
            guard model.sourceEnabled(platform.id) else { return (model.awaitsOptIn(platform.id) ? "未启用 · 打开后才接收" : "已停用", "pause.circle") }
            let count = store.snapshot.reports.filter { $0.agent.source == platform.id && $0.hookReceipt != nil }.count
            return (count == 0 ? "等待首条 Hook 回报" : "已收到 \(count) 条 Hook 回报", "antenna.radiowaves.left.and.right")
        }
        let connections = store.snapshot.connections.filter { $0.kind == platform.id }
        if !model.sourceEnabled(platform.id) { return (model.awaitsOptIn(platform.id) ? "未启用 · 打开后才扫描和接收" : "已停用", "pause.circle") }
        if connections.isEmpty {
            return (model.candidates.contains { $0.identity.source == platform.id } ? "发现待确认的说话者" : "未找到已接入的说话者", "minus.circle")
        }
        let states = connections.map { model.connectionState($0) }
        let health = PlatformHealth(states)
        if health.isFailing { return ("连接出错", "exclamationmark.triangle") }
        if health.connected > 0 {
            return (health.failed > 0 ? "已连接 · \(health.connected) 位说话者 · \(health.failed) 条异常" : "已连接 · \(health.connected) 位说话者", "checkmark.circle")
        }
        if health.pending > 0 { return ("等待连接", "clock") }
        if health.ended == health.total { return ("会话均已结束", "minus.circle") }
        return ("平台不可用", "exclamationmark.triangle")
    }
    var body: some View {
        HStack(spacing: Theme.Space.xs) {
            Label(status.text, systemImage: status.symbol)
            if let latest = store.snapshot.reports.filter({ $0.agent.source == platform.id }).map(\.receivedAt).max() {
                RelativeTimeLabel(date: latest, identifier: AXID.child(AXID.sourceDetail(platform.id), "time")).font(Theme.Font.meta)
            }
        }.accessibilityElement(children: .combine)
            .accessibilityLabel(platform.name + "连接状态").accessibilityValue(status.text)
    }
}

private struct PlatformSettingsDetail: View {
    let platform: Platform
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @State private var selecting = false
    @State private var showAllConnections = false
    private var connections: [SourceConnection] { store.snapshot.connections.filter { $0.kind == platform.id } }
    /// Shown by default: the 30 most recent. Hundreds of rows (each also exposed to
    /// accessibility) made this page slow to render and to drive.
    private static let visibleConnectionLimit = 30
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.none) {
            HStack {
                Button { ShellPreferences.shared.sourceDetail = nil } label: { Label("平台", systemImage: "chevron.left").hitArea() }
                    .accessibilityLabel("返回平台列表").accessibilityIdentifier(AXID.settings("platforms.back"))
                PlatformBadge(source: platform.id)
                Text(platform.name).font(Theme.Font.headline)
                Spacer()
            }.padding(Theme.Space.lg)
            Form {
                Section("连接") {
                    Toggle("接收\(platform.name)", isOn: Binding(get: { model.sourceEnabled(platform.id) }, set: { model.setPlatformEnabled(platform.id, $0) }))
                        .hitArea().accessibilityIdentifier(AXID.sourceToggle(platform.id))
                        .accessibilityValue(model.sourceEnabled(platform.id) ? "已开启" : "已关闭")
                    if let kind = platform.kind, platform.isShortLived {
                        AutoReceiveToggle(isOn: Binding(get: { model.sourcePreferences.automaticallyReceives(kind) }, set: { model.setAutoReceive(kind, $0) }))
                        .disabled(!model.sourceEnabled(platform.id))
                    }
                    PlatformConnectionStatus(platform: platform, model: model, store: store)
                    if SourceKind(rawValue: platform.id) != nil || platform.id == "yobiru" {
                        Button(platform.isShortLived ? "手动选择会话…" : "确认账号…") { selecting = true }
                            .disabled(!model.sourceEnabled(platform.id))
                    }
                    let agents = Dictionary(store.snapshot.agents.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
                    let all = connections.sorted { (model.latestReportDate($0.identity) ?? .distantPast) > (model.latestReportDate($1.identity) ?? .distantPast) }
                    let shown = showAllConnections ? all : Array(all.prefix(Self.visibleConnectionLimit))
                    ForEach(shown) { connection in
                        HStack {
                            VStack(alignment: .leading) {
                                Text(agents[connection.identity].map { model.displayName($0) } ?? "#\(connection.sessionID.suffix(6))")
                                    .lineLimit(1)
                                Text(model.connectionState(connection).label).font(Theme.Font.body).foregroundStyle(.secondary)
                            }
                            .accessibilityElement(children: .combine)
                            .accessibilityValue(model.connectionState(connection).label)
                            Spacer()
                            Button("断开") { model.disconnect(connection) }
                                .accessibilityLabel("断开 " + (agents[connection.identity].map { model.displayName($0) } ?? platform.name + "会话"))
                                .accessibilityIdentifier(AXID.child(AXID.sourceDetail(platform.id), "disconnect." + connection.identity.dragToken))
                        }
                    }
                    if all.count > Self.visibleConnectionLimit {
                        Button(showAllConnections ? "只显示最近 \(Self.visibleConnectionLimit) 个" : "显示全部 \(all.count) 个会话") { showAllConnections.toggle() }
                            .accessibilityIdentifier(AXID.child(AXID.sourceDetail(platform.id), "showAll"))
                    }
                }
                if platform.id == "zcode" { ZCodeQuotaSettings(monitor: model.quota) }
                if platform.id == ClaudeCodeHook.source { ClaudeCodeHookSection(model: model) }
                PlatformDefaultSettings(source: platform.id, model: model, store: store, services: model.voiceServices)
                Section {
                    SonoriDisclosure("高级") {
                        if platform.id == "grok-bot-cache", let scope = model.sourcePreferences.grokScope {
                            LabeledContent("固定账号", value: String(scope.suffix(12)))
                            Button("重置账号范围") { model.resetGrokScope() }.disabled(!connections.isEmpty)
                        }
                        Toggle("手动发现候选（需确认）", isOn: Binding(get: { model.sourcePreferences.automaticDiscovery }, set: { model.setAutomaticDiscovery($0) }))
                    }
                } footer: {
                    Text(["cursor", "grok-build"].contains(platform.id) ? "只读取会话记录，不修改平台设置。" : platform.id == ClaudeCodeHook.source ? "只接收每轮最终回复，不读取会话记录。" : "只读取回报；首次与离线补收不自动出声。")
                }
                if !model.notice.isEmpty { Text(model.notice).font(Theme.Font.body).foregroundStyle(.secondary).lineLimit(1).help(model.notice) }
            }.formStyle(.grouped)
        }.sheet(isPresented: $selecting) {
            PlatformConnectionSheet(platform: platform, model: model, store: store)
        }
    }
}

private struct ClaudeCodeHookSection: View {
    @ObservedObject var model: AppModel
    @State private var installed: Bool?
    @State private var result = ""
    var body: some View {
        Section {
            LabeledContent("Hook", value: installed.map { $0 ? "已安装" : "未安装" } ?? "检查中…")
                .accessibilityIdentifier(AXID.child(AXID.sourceDetail(ClaudeCodeHook.source), "hook"))
            HStack {
                Button(installed == true ? "重新安装" : "安装 Hook") { apply(true) }
                    .accessibilityIdentifier(AXID.child(AXID.sourceDetail(ClaudeCodeHook.source), "install"))
                if installed == true {
                    Button("移除 Hook") { apply(false) }
                        .accessibilityIdentifier(AXID.child(AXID.sourceDetail(ClaudeCodeHook.source), "uninstall"))
                }
            }
            if !result.isEmpty { Text(result).font(Theme.Font.body).foregroundStyle(.secondary) }
        } header: { Text("Claude Code Hook") } footer: {
            Text("在 ~/.claude/settings.json 加一条 Stop 钩子，先备份，保留其他设置。命令行和 Claude 桌面 App 的 Code 页共用这份设置；新开的会话生效。")
        }.task { installed = model.claudeHookInstalled() }
    }
    private func apply(_ install: Bool) {
        result = model.setClaudeHookInstalled(install)
        installed = model.claudeHookInstalled()
    }
}

private struct PlatformConnectionSheet: View {
    let platform: Platform
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @Environment(\.dismiss) private var dismiss
    @State private var selection: Set<AgentIdentity> = []
    @State private var connecting = false
    private var available: [SourceCandidate] {
        model.candidates.filter { candidate in
            candidate.identity.source == platform.id && !store.snapshot.connections.contains { $0.identity == candidate.identity }
        }
    }
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.lg) {
            Text(platform.isShortLived ? "选择 \(platform.name) 会话" : "确认 \(platform.name) 账号").font(Theme.Font.headline)
            if platform.id != "yobiru" {
                Toggle("手动发现候选（需确认）", isOn: Binding(get: { model.sourcePreferences.automaticDiscovery }, set: {
                    model.setAutomaticDiscovery($0)
                    if $0 { Task { await model.refreshCandidates() } }
                }))
                List(available, selection: $selection) { candidate in
                    VStack(alignment: .leading) {
                        Text(LineupCatalog.baseName(of: AgentProfile(id: candidate.identity, name: candidate.name, voice: store.defaultVoice), reports: []))
                        Text(LineupCatalog.workspace(of: candidate.identity) ?? platform.name).font(Theme.Font.body).foregroundStyle(.secondary)
                    }.tag(candidate.identity).help(candidate.url.path)
                        .accessibilityElement(children: .combine)
                        .accessibilityIdentifier(AXID.child(AXID.sourceDetail(platform.id), "candidate." + candidate.identity.dragToken))
                }.environment(\.defaultMinListRowHeight, Theme.Size.row).overlay { if available.isEmpty { Text("暂无候选，可手动选择文件。").foregroundStyle(.secondary) } }
                Button(model.discovering ? "正在发现…" : "刷新候选") { Task { await model.refreshCandidates() } }
                    .disabled(model.discovering || !model.sourcePreferences.automaticDiscovery)
                ForEach(model.discoveryNotices, id: \.self) { Text($0).font(Theme.Font.body).lineLimit(1).help($0) }
            }
            Text(platform.id == "yobiru" ? "选择已认证回报后，确认主机和发送者。" : "仅接收所选说话者；Grok 固定首次确认的账号。")
                .font(Theme.Font.body).foregroundStyle(.secondary)
            Text(model.notice).font(Theme.Font.body).lineLimit(1).help(model.notice)
            HStack {
                Button("选择文件…") { chooseFile() }
                Spacer()
                Button("完成") { dismiss() }.keyboardShortcut(.cancelAction)
                if platform.id != "yobiru" {
                    Button(connecting ? "接入中…" : "接收所选") {
                        connecting = true
                        Task { await model.confirmCandidates(selection); selection = []; connecting = false }
                    }.disabled(connecting || selection.isEmpty).keyboardShortcut(.defaultAction)
                }
            }
        }.padding(Theme.Space.xxl).frame(width: Theme.Size.connectionWidth, height: platform.id == "yobiru" ? Theme.Size.receiptHeight : Theme.Size.connectionHeight)
            .disabled(connecting)
    }
    private func chooseFile() {
        let panel = model.makeSourcePanel(source: platform.id)
        guard let window = NSApp.keyWindow else { return }
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let url = panel.url else { return }
            Task { @MainActor in await model.attach(url, source: platform.id) }
        }
    }
}

private struct PlatformDefaultSettings: View {
    let source: String
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var services: VoiceServices
    private var defaults: PlatformDefaults { model.sourcePreferences.defaults?[source] ?? PlatformDefaults() }
    private func update(_ change: (inout PlatformDefaults) -> Void) {
        model.perform { try store.updatePlatformDefaults(for: source, change) }
    }
    private var entries: [LineupCatalog.Entry] { model.voiceDirectory.snapshot.entries }
    /// Browsing choices; nil follows the saved voice so reopening shows where it lives.
    @State private var pickedProvider: String?
    @State private var pickedLanguage: VoiceLanguage?
    private var provider: String? { pickedProvider ?? defaults.voice?.provider }
    private var language: VoiceLanguage? {
        guard let provider else { return nil }
        let offered = LineupCatalog.languages(of: provider, in: entries)
        let saved = defaults.voice.flatMap { voice in voice.provider == provider ? VoiceLanguage(rawValue: String(voice.language.prefix(2))) : nil }
        return [pickedLanguage, saved].compactMap { $0 }.first { offered.contains($0) } ?? offered.first
    }
    private var selectedVoice: String {
        guard let voice = defaults.voice else { return "" }
        return voice.provider + ":" + voice.voiceID + ":" + voice.language
    }
    private func voiceKey(_ entry: LineupCatalog.Entry) -> String { entry.binding.provider + ":" + entry.binding.voiceID + ":" + entry.binding.language }
    var body: some View {
        let selection = selectedVoice
        let voices = provider.flatMap { provider in language.map { LineupCatalog.voices(of: provider, language: $0, in: entries) } } ?? []
        Section {
            Picker("声音服务", selection: Binding(get: { provider ?? "global" }, set: { value in
                if value == "global" { pickedProvider = nil; pickedLanguage = nil; update { $0.voice = nil } }
                else { pickedProvider = value; pickedLanguage = nil }
            })) {
                Text("跟随全局（系统声音）").tag("global")
                ForEach(LineupCatalog.providers(in: entries), id: \.self) { provider in
                    Text(services.available(provider) ? LineupCatalog.providerName(provider) : "\(LineupCatalog.providerName(provider))（未连接）").tag(provider)
                }
            }.accessibilityIdentifier(AXID.child(AXID.sourceDetail(source), "voiceProvider"))
            if let provider {
                Picker("语言", selection: Binding(get: { language ?? .chinese }, set: { pickedLanguage = $0 })) {
                    ForEach(LineupCatalog.languages(of: provider, in: entries), id: \.self) { Text(LineupCatalog.languageLabel($0)).tag($0) }
                }.accessibilityIdentifier(AXID.child(AXID.sourceDetail(source), "voiceLanguage"))
                Picker("音色", selection: Binding(get: { selection }, set: { id in
                    guard let entry = voices.first(where: { voiceKey($0) == id }) else { return }
                    model.perform {
                        try model.voiceDirectory.ensureAvailable([entry.binding])
                        update { $0.voice = store.defaultVoice.binding(entry.binding) }
                    }
                })) {
                    if !voices.contains(where: { voiceKey($0) == selection }) {
                        Text(defaults.voice.map { "当前：\(LineupCatalog.voiceName($0))" } ?? "请选择音色").tag(selection)
                    }
                    ForEach(voices, id: \.selfKey) { entry in Text(entry.binding.name).tag(voiceKey(entry)) }
                }.disabled(!services.available(provider)).accessibilityIdentifier(AXID.child(AXID.sourceDetail(source), "voice"))
                if !services.available(provider) {
                    Text("先在“声音服务”里连接\(LineupCatalog.providerName(provider))，再选音色。").font(Theme.Font.body).foregroundStyle(.secondary)
                }
            }
            Picker("提示规则", selection: Binding(get: { defaults.milestoneRule?.effectiveAnnouncement ?? .milestones }, set: { rule in
                update { var value = $0.milestoneRule ?? MilestoneRule(); value.announcement = rule; $0.milestoneRule = value }
            })) { ForEach(AnnouncementRule.allCases, id: \.self) { Text($0.label).tag($0) } }
            Picker("朗读方式", selection: Binding<Int>(get: { defaults.reading.map { $0.summary ? 2 : 1 } ?? 0 }, set: { value in
                update {
                    if value == 0 { $0.reading = nil }
                    else { var reading = $0.reading ?? store.snapshot.milestoneReading ?? ReadingSettings(); reading.summary = value == 2; $0.reading = reading }
                }
            })) { Text("跟随全局").tag(0); Text("读原文").tag(1); Text("读摘要").tag(2) }
            if defaults.reading != nil {
                Picker("朗读语言", selection: Binding(get: { defaults.reading?.language ?? .original }, set: { language in update { $0.reading?.language = language } })) {
                    ForEach(ReadingLanguage.allCases, id: \.self) { Text($0.label).tag($0) }
                }
            }
            Toggle("同平台自动错开音色", isOn: Binding(get: { defaults.automaticallySeparateVoices ?? false }, set: { enabled in update { $0.automaticallySeparateVoices = enabled } }))
        } header: { Text("平台默认") } footer: {
            Text("影响后续任务；自动错开仅用于新接入的说话者。")
        }.onAppear {
            services.refresh()
        }.onChange(of: source) { _, _ in pickedProvider = nil; pickedLanguage = nil }
    }
}

private extension LineupCatalog.Entry {
    var selfKey: String { id + ":" + binding.language }
}

struct GeneralPlaybackSettings: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    private func readingBinding<Value>(_ keyPath: WritableKeyPath<ReadingSettings, Value>) -> Binding<Value> {
        Binding(get: { (store.snapshot.milestoneReading ?? ReadingSettings())[keyPath: keyPath] }, set: { value in
            model.perform { try store.updateDefaultReading { $0[keyPath: keyPath] = value } }
        })
    }
    var body: some View {
        Toggle("自动朗读", isOn: Binding(get: { store.snapshot.automatic }, set: { value in model.perform { try store.setAutomatic(value) } }))
            .accessibilityIdentifier(AXID.settings("automatic")).accessibilityValue(store.snapshot.automatic ? "已开启" : "已关闭").hitArea()
        Toggle("勿扰时段", isOn: Binding(get: { store.snapshot.quietHoursEnabled }, set: { value in model.perform { try store.setQuietHours(enabled: value) } }))
            .accessibilityIdentifier(AXID.settings("quietHours")).accessibilityValue(store.snapshot.quietHoursEnabled ? "已开启" : "已关闭").hitArea()
        HStack {
            Picker("从", selection: Binding(get: { store.snapshot.quietStart }, set: { value in model.perform { try store.setQuietHours(start: value) } })) { ForEach(0..<24) { Text("\($0):00").tag($0) } }
            Picker("到", selection: Binding(get: { store.snapshot.quietEnd }, set: { value in model.perform { try store.setQuietHours(end: value) } })) { ForEach(0..<24) { Text("\($0):00").tag($0) } }
        }.disabled(!store.snapshot.quietHoursEnabled)
        Picker("默认朗读方式", selection: readingBinding(\.summary)) { Text("读原文").tag(false); Text("读摘要").tag(true) }
        Picker("默认朗读语言", selection: readingBinding(\.language)) { ForEach(ReadingLanguage.allCases, id: \.self) { Text($0.label).tag($0) } }
    }
}
