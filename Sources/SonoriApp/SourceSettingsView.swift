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
                        Text("Hook 在行内直接安装，在详情页移除；安装不代表已收到回报。什么时候播、怎么开头在「播报」页设置。")
                            .font(Theme.Font.meta).foregroundStyle(.secondary)
                    }
                    ForEach(Platform.all) { platform in
                        let link = PlatformLink.resolve(platform, model: model, store: store)
                        HStack {
                            Button { preferences.sourceDetail = platform.id } label: {
                                SonoriRow {
                                    PlatformBadge(source: platform.id)
                                    VStack(alignment: .leading, spacing: Theme.Space.xs) {
                                        Text(platform.name)
                                        PlatformConnectionStatus(platform: platform, link: link, store: store)
                                            .font(Theme.Font.body).foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                    Image(systemName: "chevron.right").foregroundStyle(.secondary)
                                }.contentShape(Rectangle())
                            }.buttonStyle(SonoriRowStyle()).accessibilityIdentifier(AXID.sourceDetail(platform.id)).accessibilityLabel("打开 " + platform.name + " 详情").accessibilityElement(children: .combine)
                                .accessibilityHint("打开平台详情")
                            // One action at most, only while the platform is on but cannot report yet (#311);
                            // the switch is the row's control for every other state.
                            if link.offersInstall {
                                Button("安装 Hook") { model.installHook(platform.id) }
                                    .accessibilityIdentifier(AXID.child(AXID.sourceDetail(platform.id), "install"))
                                    .accessibilityHint("写入 " + platform.name + " 的 hook 文件并开始接收")
                            }
                            Toggle(platform.name, isOn: Binding(get: { model.sourceEnabled(platform.id) }, set: { model.setPlatformEnabled(platform.id, $0) }))
                                .labelsHidden().toggleStyle(.switch)
                                .accessibilityIdentifier(AXID.sourceToggle(platform.id))
                                .accessibilityLabel("接收 " + platform.name).accessibilityValue(model.sourceEnabled(platform.id) ? "已开启" : "已关闭").hitArea()
                                // The switch style reports AXPress without toggling, so VoiceOver could not change it (#168).
                                .accessibilityAction { model.setPlatformEnabled(platform.id, !model.sourceEnabled(platform.id)) }
                        }.padding(.vertical, Theme.Space.sm)
                    }
                    ActionNotice(model: model)
                }.formStyle(.grouped)
                    // On the Form, not the Group above it: a Group is no accessibility element, so an identifier
                    // there lands on the first child and, in the detail state, hid the back button's own (#325).
                    .accessibilityIdentifier(AXID.sourceSettings)
                    // Read from disk once per visit, so a hook file edited by hand shows after reopening the page.
                    .task { model.refreshInstalledHooks() }
            }
        }
    }
}

/// One vocabulary for every platform, DSH included: the typed link and its symbol, never a
/// listener's log line (#313).
private struct PlatformConnectionStatus: View {
    let platform: Platform
    let link: PlatformLink
    @ObservedObject var store: InboxStore
    var body: some View {
        let reports = store.snapshot.reports.filter { $0.agent.source == platform.id }
        let text = link.label(reportCount: reports.isEmpty ? nil : reports.count)
        HStack(spacing: Theme.Space.xs) {
            Label(text, systemImage: link.symbol)
            if let latest = reports.map(\.receivedAt).max() {
                RelativeTimeLabel(date: latest, identifier: AXID.child(AXID.sourceDetail(platform.id), "time")).font(Theme.Font.meta)
            }
        }.accessibilityElement(children: .combine)
            .accessibilityLabel(platform.name + "连接状态").accessibilityValue(text)
    }
}

/// The shared action notice (install and remove results, save failures), which the panel and the
/// lineup footer show too; nothing while there is none (#312).
private struct ActionNotice: View {
    @ObservedObject var model: AppModel
    var body: some View {
        if !model.notice.isEmpty {
            Text(model.notice).font(Theme.Font.body).foregroundStyle(.secondary).lineLimit(2).help(model.notice)
                .accessibilityIdentifier(AXID.child(AXID.sourceSettings, "notice"))
        }
    }
}

private struct PlatformSettingsDetail: View {
    let platform: Platform
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    private var footer: String {
        switch platform.id {
        case CindyHook.source: "只接收 Cindy 插件发来的最终回复，不补播历史。"
        case "deepseek-harness": "只读监听新任务的最终回复，不保存正文副本。"
        case AntigravityHook.source: "每轮对话完成时按 Hook 路径读取最终回复并播报，不轮询其他会话。"
        case GrokBotCache.source: "监听本机新消息并按 Bot 区分说话者，群聊不播。"
        case HerdrFeed.source: "接收智能体开始、完成与待确认状态；已有独立 Hook 的平台不重复播。"
        default: "只接收每轮开始信号和最终回复，不读取历史会话。"
        }
    }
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
                Section("接收") {
                    Toggle("接收\(platform.name)", isOn: Binding(get: { model.sourceEnabled(platform.id) }, set: { model.setPlatformEnabled(platform.id, $0) }))
                        .hitArea().accessibilityIdentifier(AXID.sourceToggle(platform.id))
                        .accessibilityValue(model.sourceEnabled(platform.id) ? "已开启" : "已关闭")
                    PlatformConnectionStatus(platform: platform, link: PlatformLink.resolve(platform, model: model, store: store), store: store)
                }
                PlatformDefaultSettings(source: platform.id, model: model, store: store, services: model.voiceServices)
                PlatformSpeakersSection(platform: platform, model: model, store: store)
                if HookInstaller.hookFile(for: platform.id) != nil { HookInstallSection(platform: platform, model: model) }
                else if platform.id == "deepseek-harness" { DSHInstructions(model: model, platform: platform) }
                else if platform.id == CindyHook.source {
                    Section("接入 Cindy") {
                        Text("在 Cindy 导入 Sonori 插件并保持 Sonori 运行，完成一条新任务即可播报。")
                    }
                }
                Section { EmptyView() } footer: {
                    Text(footer)
                }
                // Only an action's outcome here: this platform's standing is the 接收 row above, and the
                // all-platform receive notice put another platform's 「已收到回报。」 on this page (#311).
                ActionNotice(model: model)
            }.formStyle(.grouped)
        }
    }
}

/// This platform's speakers, each opening the same voice, persona and delivery editor as the
/// lineup drawer, so choosing a voice does not need a detour through ⌘L.
private struct PlatformSpeakersSection: View {
    let platform: Platform
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @State private var editing: AgentProfile?
    private var speakers: [AgentProfile] {
        store.snapshot.agents.filter { $0.id.source == platform.id && ($0.id.isPlatformSpeaker || $0.id.isProjectSpeaker) }
            .sorted { $0.id.isPlatformSpeaker != $1.id.isPlatformSpeaker ? $0.id.isPlatformSpeaker : model.displayName($0).localizedStandardCompare(model.displayName($1)) == .orderedAscending }
    }
    var body: some View {
        let speakers = speakers
        Section {
            if speakers.isEmpty {
                Text(platform.speakerPolicy == .project ? "收到首条回报后，项目说话者会出现在这里，可单独设置音色与人设。" : "收到首条回报后，说话者会出现在这里，可单独设置音色与人设。")
                    .foregroundStyle(.secondary).accessibilityIdentifier(AXID.child(AXID.sourceDetail(platform.id), "speakers.empty"))
            }
            ForEach(speakers) { profile in
                let resolved = store.resolvedProfile(profile)
                let persona = PersonaLibrary.shared.catalog[resolved.voice.style ?? store.snapshot.persona]?.name ?? "标准"
                Button { editing = profile } label: {
                    SonoriRow {
                        VStack(alignment: .leading, spacing: Theme.Space.xs) {
                            Text(model.displayName(profile))
                            Text("\(persona)  \(LineupCatalog.voice(of: resolved).name)").font(Theme.Font.meta).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Text("设置音色").foregroundStyle(.secondary)
                        Image(systemName: "chevron.right").foregroundStyle(.secondary)
                    }.contentShape(Rectangle())
                }.buttonStyle(SonoriRowStyle()).accessibilityElement(children: .combine)
                    .accessibilityLabel("\(model.displayName(profile))，\(persona)，\(LineupCatalog.voice(of: resolved).name)").accessibilityHint("选择音色、人设和演绎")
                    .accessibilityIdentifier(AXID.child(AXID.sourceDetail(platform.id), "speaker." + profile.id.dragToken))
            }
        } header: { Text(speakers.isEmpty ? "说话者" : "说话者（\(speakers.count)）") }
        .sheet(item: $editing) { profile in
            SpeakerVoiceSheet(identity: profile.id, model: model, store: store) { editing = nil }
        }
    }
}
private struct SpeakerVoiceSheet: View {
    let identity: AgentIdentity
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    let close: () -> Void
    @FocusState private var searchField: LineupSearchField?
    var body: some View {
        if let profile = store.snapshot.agents.first(where: { $0.id == identity }) {
            LineupVoiceDrawer(profile: profile, model: model, store: store, player: model.player, services: model.voiceServices, searchField: $searchField, close: close)
                .frame(minWidth: Theme.Size.inspectorIdeal, idealWidth: Theme.Size.inspectorMax, minHeight: Theme.Size.connectionHeight, idealHeight: Theme.Size.settingsHeight)
        } else {
            Button("完成", action: close).padding(Theme.Space.lg)
        }
    }
}

/// Claude Code, Codex and Antigravity: Sonori writes one start and one `Stop` entry into the agent's own hook file.
private struct HookInstallSection: View {
    let platform: Platform
    @ObservedObject var model: AppModel
    @State private var needsUpgrade = false
    private var installed: Bool { model.installedHooks.contains(platform.id) }
    private var file: String {
        (try? HookInstaller(home: model.sourceRoots.home, platform: platform.id, grokHome: model.sourceRoots.grokHome))?.settings.path ?? ""
    }
    var body: some View {
        Section {
            LabeledContent("Hook", value: installed ? "已安装" : needsUpgrade ? "需更新" : "未安装")
                .accessibilityIdentifier(AXID.child(AXID.sourceDetail(platform.id), "hook"))
            HStack {
                // Both write within the frame; the outcome shows in the shared notice and the 接收 row,
                // which read the published set (#310, #312).
                Button(installed ? "重新安装" : needsUpgrade ? "更新 Hook" : "安装 Hook") { model.installHook(platform.id); refresh() }
                    .accessibilityIdentifier(AXID.child(AXID.sourceDetail(platform.id), "install"))
                if installed {
                    Button("移除 Hook", role: .destructive) { model.removeHook(platform.id); refresh() }
                        .accessibilityIdentifier(AXID.child(AXID.sourceDetail(platform.id), "uninstall"))
                }
            }
        } header: { Text("\(platform.name) Hook") } footer: {
            Text(footer).font(Theme.Font.mono)
        }.task(id: platform.id) { refresh() }
    }
    private var footer: String {
        "\(file)（新开会话生效）"
    }
    private func refresh() {
        needsUpgrade = (try? HookInstaller(home: model.sourceRoots.home, platform: platform.id, grokHome: model.sourceRoots.grokHome))?.needsUpgrade() ?? false
    }
}

/// DSH needs no plugin or model credentials.
private struct DSHInstructions: View {
    @ObservedObject var model: AppModel
    let platform: Platform
    var body: some View {
        Section {
            Text(model.dshStatus)
            Text("只读监听新任务的完成回复，无需插件。").font(Theme.Font.body)
        } header: { Text("\(platform.name) 只读监听") } footer: {
            Text("~/.dsh/sessions").font(Theme.Font.mono)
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
    /// The platform's voice cannot speak its reading language, so playback refuses its reports.
    private var languageMismatch: Bool {
        let voice = defaults.voice ?? store.defaultVoice
        return !(defaults.reading ?? store.snapshot.milestoneReading ?? ReadingSettings()).language.accepts(voice.language, provider: voice.provider)
    }
    @State private var choosing = true
    @State private var connectingProvider: VoiceProvider?
    @State private var query = ""
    var body: some View {
        Section {
            LabeledContent("默认音色", value: defaults.voice.map { "\(LineupCatalog.providerName($0.provider))  \(LineupCatalog.voiceName($0))" } ?? "跟随全局（系统声音）")
                .accessibilityIdentifier(AXID.child(AXID.sourceDetail(source), "currentVoice"))
            if defaults.voice != nil {
                Button("恢复默认") { update { $0.voice = nil } }
                    .accessibilityIdentifier(AXID.child(AXID.sourceDetail(source), "followGlobalVoice"))
            }
            TextField("搜索服务商或音色（如 OpenAI、Alloy）", text: $query)
                .labelsHidden().textFieldStyle(SonoriTextFieldStyle())
                .accessibilityIdentifier(AXID.child(AXID.sourceDetail(source), "searchVoice"))
            SonoriDisclosure("选择默认音色", isExpanded: $choosing) {
                VoicePicker(entries: entries, current: defaults.voice.map { LineupVoice(provider: $0.provider, voiceID: $0.voiceID, name: LineupCatalog.voiceName($0), language: $0.language, model: $0.model) },
                            configured: Set(services.configured.map(\.rawValue)), identifier: AXID.child(AXID.sourceDetail(source), "defaultVoice"),
                            query: query,
                            select: { entry in
                                model.perform {
                                    try model.voiceDirectory.ensureAvailable([entry.binding])
                                    update { $0.voice = ($0.voice ?? store.defaultVoice).binding(entry.binding) }
                                }
                            }, connect: { id in
                                if let provider = VoiceProvider(rawValue: id) { connectingProvider = provider }
                                else { ShellPreferences.shared.panel = .voices }
                            }, preview: { entry in
                                var preview = AgentProfile(id: .platformSpeaker(source), name: Platform.name(of: source), voice: (defaults.voice ?? store.defaultVoice).binding(entry.binding))
                                preview.overridesDefaults = true
                                preview.catalogVoice = entry.binding
                                _ = model.player.preview(preview)
                            }, resetQuery: { query = "" })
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
            if languageMismatch {
                Text("朗读语言与音色不兼容，请改选对应语言的音色或朗读语言。").foregroundStyle(.secondary)
                    .accessibilityIdentifier(AXID.child(AXID.sourceDetail(source), "languageWarning"))
            }
        } header: { Text("默认音色与朗读") }
        .sheet(item: $connectingProvider) { provider in
            VoiceConnectionSheet(provider: provider, services: services, store: store)
        }
        .onAppear {
            services.refresh()
        }.onChange(of: source) { _, _ in choosing = true; query = "" }
    }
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
