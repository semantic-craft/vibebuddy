import SwiftUI
import SonoriCore
import SonoriAudio

/// 设置 › 播报: when Sonori speaks, how every announcement opens, and which speakers are muted.
/// Only moments the hooks actually deliver get a switch; 「等你决定」 has no hook event yet, so it is absent.
struct AnnounceSettingsView: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject private var library = PersonaLibrary.shared
    private var announcements: AnnouncementPreferences { store.announcements }
    private func ax(_ element: String) -> String { AXID.settings("announce." + element) }
    var body: some View {
        Form {
            Section {
                Toggle("任务开始时", isOn: Binding(get: { model.sourcePreferences.announcesTurnStart }, set: { value in model.perform { try store.setAnnouncesTurnStart(value) } }))
                    .hitArea().accessibilityIdentifier(ax("turnStart")).accessibilityValue(model.sourcePreferences.announcesTurnStart ? "已开启" : "已关闭")
                Text("智能体接到任务就说一句开场，口吻来自人设的「开场」段；不经模型。").font(Theme.Font.meta).foregroundStyle(.secondary)
                Toggle("任务完成时", isOn: Binding(get: { model.sourcePreferences.announcesTurnFinish }, set: { value in model.perform { try store.setAnnouncesTurnFinish(value) } }))
                    .hitArea().accessibilityIdentifier(ax("turnFinish")).accessibilityValue(model.sourcePreferences.announcesTurnFinish ? "已开启" : "已关闭")
                Text("最终回复到了播完成回报：读原文或摘要，按说话者设置。关闭后只收不播。").font(Theme.Font.meta).foregroundStyle(.secondary)
            } header: { Text("什么时候说") } footer: {
                Text("一条播报 = 前缀语 + 内容。这里定全局规则，阵容里可按说话者覆盖。")
            }
            Section("怎么开头") {
                Picker("默认前缀语", selection: Binding(get: { announcements.prefixMode }, set: { mode in model.perform { try store.updateAnnouncements { $0.prefixMode = mode } } })) {
                    ForEach(PrefixMode.allCases, id: \.self) { Text($0.label).tag($0) }
                }.accessibilityIdentifier(ax("prefixMode"))
                if announcements.prefixMode == .custom {
                    TextField("自定义前缀语", text: Binding(get: { announcements.customPrefix }, set: { text in model.perform { try store.updateAnnouncements { $0.customPrefix = text } } }), prompt: Text("例如：小 X 报告"))
                        .accessibilityIdentifier(ax("customPrefix"))
                }
                Toggle(isOn: Binding(get: { announcements.introducesSessions }, set: { value in model.perform { try store.updateAnnouncements { $0.introducesSessions = value } } })) {
                    VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                        Text("新会话第一次开口先自我介绍")
                        Text("「我是〈说话者〉，用〈人设〉的声音」，之后只说前缀语。").font(Theme.Font.meta).foregroundStyle(.secondary)
                    }
                }.hitArea().accessibilityIdentifier(ax("introduce")).accessibilityLabel("新会话第一次开口先自我介绍").accessibilityValue(announcements.introducesSessions ? "已开启" : "已关闭")
                VStack(alignment: .leading, spacing: Theme.Space.xs) {
                    Text("听起来会是").font(Theme.Font.meta).fontWeight(.semibold).foregroundStyle(.secondary)
                    Text(Self.sampleLine(speaker: sampleSpeaker, preferences: announcements, persona: library.catalog[store.snapshot.persona]?.name, turnStart: model.sourcePreferences.announcesTurnStart))
                        .font(Theme.Font.body).fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier(ax("sample"))
                }.padding(.vertical, Theme.Space.xs)
            }
            Section {
                let muted = announcements.mutedSpeakers.sorted { $0.since > $1.since }
                if muted.isEmpty {
                    Text("没有静音的项目。在阵容的项目行上打开「静音」，或在菜单栏面板里按「静音 15 分钟」。")
                        .font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("noneMuted"))
                }
                ForEach(muted, id: \.speaker) { entry in
                    HStack(spacing: Theme.Space.md) {
                        PlatformBadge(source: entry.speaker.source, size: Theme.Size.tileInline)
                        VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                            Text(speakerName(entry.speaker)).fontWeight(.medium)
                            Text(Self.mutedSince(entry.since)).font(Theme.Font.meta).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Button("恢复播报") { model.perform { try store.setMuted(false, speaker: entry.speaker) } }
                            .accessibilityIdentifier(ax("unmute." + entry.speaker.dragToken))
                            .accessibilityLabel("恢复播报 " + speakerName(entry.speaker))
                    }.accessibilityElement(children: .contain).accessibilityIdentifier(ax("muted." + entry.speaker.dragToken))
                }
            } header: { Text("静音的项目") } footer: {
                Text("静音项目的回报照常收进来，只是不排队播放；菜单栏的「静音 15 分钟」是全局的。")
            }
        }.formStyle(.grouped).accessibilityIdentifier(ax("settings"))
    }
    /// The first project speaker in the lineup, else a stand-in, so the sample sounds like this Mac.
    private var sampleSpeaker: AgentProfile {
        store.snapshot.agents.first { $0.id.isProjectSpeaker }
            ?? AgentProfile(id: .projectSpeaker("claude-code", project: "sample"), name: "Claude Code · sonori", voice: store.defaultVoice)
    }
    private func speakerName(_ identity: AgentIdentity) -> String {
        store.snapshot.agents.first { $0.id == identity }.map { model.displayName($0) } ?? store.historicalName(for: identity)
    }
    /// 「自 10月20日 11:02 起只记不播」: the same Chinese wording the connection rows use (#317).
    static func mutedSince(_ date: Date) -> String { "自 \(DateText.short(date)) 起只记不播" }
    /// Two announcements as the current rules would word them: a start and a finish.
    static func sampleLine(speaker: AgentProfile, preferences: AnnouncementPreferences, persona: String?, turnStart: Bool) -> String {
        let prefix = SpeechPrefix.text(speaker: speaker, preferences: preferences) ?? speaker.name
        let intro = preferences.introducesSessions ? SpeechPrefix.introduction(name: speaker.name, persona: persona, language: .chinese) : prefix + "。"
        let first = turnStart ? "「\(intro)收到，开始处理。」" : "「\(intro)PR 232 已合并，分支已删。」"
        return turnStart ? first + "…… 「\(prefix)。PR 232 已合并，分支已删。」" : first
    }
}
