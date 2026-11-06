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
        case CindyHook.source: "只接收 Cindy 插件送来的最终回复。不播开始信号、不补播历史；Sonori 未运行时跳过回报，发送失败不影响 Cindy 对话。"
        case "deepseek-harness": "文件变化时只读新增内容，完成后播报最终回复；不保存正文副本、不补播历史任务。"
        case AntigravityHook.source: "Antigravity 的钩子不带正文：每次收到钩子，Sonori 按钩子给的路径读一次该轮的 transcript，取用户输入做开场、取最后的回复做回报；中途停止、出错或达到上限的一轮不播完成。不轮询，不读其他会话。"
        case GrokBotCache.source: "Grok Bot 没有本机钩子：开启后 Sonori 监听 Grok Bot 桌面版在本机的会话缓存，你发消息时播开场，Bot 每条回复到达即播，每个 Bot 是一位说话者、可单独选声音。只播开启之后的新消息，不轮询，不保存回报，不读登录信息；群聊不播。"
        case HerdrFeed.source: "Herdr 只报告智能体状态、不带回复正文：开启后 Sonori 连接 Herdr 的本机 socket，智能体开始时播开场，完成时说「完成了」，等授权时说「在等你确认」。每个智能体在每个项目是一位说话者、可单独选声音。Claude Code、Codex、Antigravity、Grok Build、DeepSeek Harness 由各自的钩子播报，Herdr 里不重复播。不轮询，不读窗格内容，不保存回报。"
        default: "只接收每轮的开始信号和最终回复，不读取会话记录。"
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
                PlatformSpeakersSection(platform: platform, model: model, store: store)
                if HookInstaller.hookFile(for: platform.id) != nil { HookInstallSection(platform: platform, model: model) }
                else if platform.id == "deepseek-harness" { DSHInstructions(model: model, platform: platform) }
                else if platform.id == CindyHook.source {
                    Section("接入 Cindy") {
                        Text("在 Cindy 导入 Sonori 插件，允许最终回复订阅和随包 Node 工作进程。开启此处的接收开关并保持 Sonori 运行，再完成一条新任务。")
                        Text("等待回报不代表插件已安装；本页不修改 Cindy 的配置。")
                            .foregroundStyle(.secondary)
                    }
                }
                PlatformDefaultSettings(source: platform.id, model: model, store: store, services: model.voiceServices)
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
                Text(platform.speakerPolicy == .project ? "收到第一条回报后，每位说话者会出现在这里，可分别选音色、人设和演绎。" : "收到第一条回报后，平台说话者会出现在这里，可选音色、人设和演绎。")
                    .foregroundStyle(.secondary).accessibilityIdentifier(AXID.child(AXID.sourceDetail(platform.id), "speakers.empty"))
            }
            ForEach(speakers) { profile in
                let resolved = store.resolvedProfile(profile)
                let persona = PersonaLibrary.shared.catalog[resolved.voice.style ?? store.snapshot.persona]?.name ?? "标准"
                Button { editing = profile } label: {
                    SonoriRow {
                        VStack(alignment: .leading, spacing: Theme.Space.xs) {
                            Text(model.displayName(profile))
                            Text("\(persona) · \(LineupCatalog.voice(of: resolved).name)").font(Theme.Font.meta).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Text("选择声音").foregroundStyle(.secondary)
                        Image(systemName: "chevron.right").foregroundStyle(.secondary)
                    }.contentShape(Rectangle())
                }.buttonStyle(SonoriRowStyle()).accessibilityElement(children: .combine)
                    .accessibilityLabel("\(model.displayName(profile))，\(persona)，\(LineupCatalog.voice(of: resolved).name)").accessibilityHint("选择音色、人设和演绎")
                    .accessibilityIdentifier(AXID.child(AXID.sourceDetail(platform.id), "speaker." + profile.id.dragToken))
            }
        } header: { Text(speakers.isEmpty ? "说话者" : "说话者 · \(speakers.count)") }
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
                .frame(minWidth: Theme.Size.inspectorIdeal, idealWidth: Theme.Size.inspectorMax, minHeight: 420, idealHeight: 600, maxHeight: 640)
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
            LabeledContent("Hook", value: installed ? "已安装" : needsUpgrade ? "需更新（缺一条钩子）" : "未安装")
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
            Text(footer)
        }.task(id: platform.id) { refresh() }
    }
    private var footer: String {
        switch platform.id {
        case CodexHook.source: "在 \(file) 加 UserPromptSubmit 与 Stop 两条钩子，先备份，保留其他设置。Codex CLI 与 Codex 桌面 App 共用这份文件；新开的会话生效。"
        case GrokBuildHook.source: "在 \(file) 加 UserPromptSubmit 与 Stop 两条钩子，只修改 Sonori 的文件并先备份。新开的 Grok Build 会话生效；可用 grok inspect 或 /hooks 核对。自定义 GROK_HOME 时，可用仓库安装脚本的 --grok-home 指定。"
        case AntigravityHook.source: "在 \(file) 加名为 sonori 的一组钩子（PreInvocation 与 Stop），先备份，保留其他钩子。Antigravity 桌面 App（2.6.0 及以上）、IDE 与 agy 命令行共用这份文件；新开的会话生效。"
        case ZCodeHook.source: "在 \(file) 的 hooks.events 加 UserPromptSubmit 与 Stop 两条 process 钩子，先备份，保留其他设置。hooks.enabled 未设置时打开它；已显式关闭时不改动，需要先自行打开。ZCode CLI 与桌面 App 共用这份配置，新开的会话生效。"
        default: "在 \(file) 加 UserPromptSubmit 与 Stop 两条钩子，先备份，保留其他设置。命令行和 Claude 桌面 App 的 Code 页共用这份设置；新开的会话生效。"
        }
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
            Text("只读监听新任务的完成回复，无需插件。启用前的任务不补播，回报正文只保留在内存。").font(Theme.Font.body)
        } header: { Text("\(platform.name) 只读监听") } footer: {
            Text("读取 ~/.dsh/sessions 的新增内容；不修改或复制会话文件。")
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
    @State private var choosing = false
    var body: some View {
        Section {
            LabeledContent("默认音色", value: defaults.voice.map { LineupCatalog.voiceName($0) } ?? "跟随全局（系统声音）")
                .accessibilityIdentifier(AXID.child(AXID.sourceDetail(source), "currentVoice"))
            if defaults.voice != nil {
                Button("改回跟随全局（系统声音）") { update { $0.voice = nil } }
                    .accessibilityIdentifier(AXID.child(AXID.sourceDetail(source), "followGlobalVoice"))
            }
            SonoriDisclosure("选择默认音色", isExpanded: $choosing) {
                VoicePicker(entries: entries, current: defaults.voice.map { LineupVoice(provider: $0.provider, voiceID: $0.voiceID, name: LineupCatalog.voiceName($0), language: $0.language, model: $0.model) },
                            configured: Set(services.configured.map(\.rawValue)), identifier: AXID.child(AXID.sourceDetail(source), "defaultVoice"),
                            select: { entry in
                                model.perform {
                                    try model.voiceDirectory.ensureAvailable([entry.binding])
                                    update { $0.voice = ($0.voice ?? store.defaultVoice).binding(entry.binding) }
                                }
                            }, connect: { _ in
                                ShellPreferences.shared.panel = .voices
                            })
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
                Text("朗读语言与音色不兼容，回报不会朗读；请改选对应语言的音色或朗读语言。").foregroundStyle(.secondary)
                    .accessibilityIdentifier(AXID.child(AXID.sourceDetail(source), "languageWarning"))
            }
        } header: { Text("平台默认") } footer: {
            Text("新说话者默认用这里的音色；已在上面单独选过音色的说话者不受影响。人设和演绎在每位说话者里选。")
        }.onAppear {
            services.refresh()
        }.onChange(of: source) { _, _ in choosing = false }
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
