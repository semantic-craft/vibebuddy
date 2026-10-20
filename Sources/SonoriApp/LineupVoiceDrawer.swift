import SwiftUI
import AVFoundation
import SonoriCore
import SonoriAudio

struct LineupVoiceDrawer: View {
    let profile: AgentProfile
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    @ObservedObject var services: VoiceServices
    @FocusState.Binding var searchField: LineupSearchField?
    let close: () -> Void
    @State private var grokEntries: [LineupCatalog.Entry]?
    private var catalogEntries: [LineupCatalog.Entry] {
        let base = model.voiceDirectory.snapshot.entries
        guard let grokEntries else { return base }
        return base.filter { $0.binding.provider != "grok" } + grokEntries
    }
    @State private var errorMessage: String?
    @State private var choosingVoice = false
    @ObservedObject private var preferences = ShellPreferences.shared
    @State private var query = ""
    @Environment(\.openSettings) private var openSettings
    private func connectProvider() {
        ShellPreferences.shared.panel = .voices
        NSApp.setActivationPolicy(.regular)
        openSettings()
        NSApp.activate(ignoringOtherApps: true)
    }
    private var effectiveProfile: AgentProfile { store.resolvedProfile(profile) }
    private func speakerName(_ id: AgentIdentity) -> String { store.snapshot.agents.first { $0.id == id }.map(model.displayName) ?? model.sourceLabel(id.source) }
    private var grokCatalogLanguage: String {
        let reading = effectiveProfile.reading ?? store.inheritedReading(for: profile.id.source)
        let current = effectiveProfile.voice.binding(effectiveProfile.catalogVoice)
        return VoiceProfile(voiceID: "", language: current.language, provider: "grok").forReading(reading.language).language
    }
    var body: some View {
        Form {
            Section {
                HStack(spacing: Theme.Space.sm) {
                    PlatformBadge(source: profile.id.source)
                    TextField("名称", text: Binding(get: { profile.name }, set: { name in
                        model.perform { try store.editAgent(profile.id, name: name, avatar: profile.avatar, department: profile.department) }
                    })).accessibilityIdentifier(ax("name"))
                    Button("完成", action: close).accessibilityIdentifier(ax("close"))
                }
            }
            Section("声音") {
                LabeledContent("设置", value: InheritanceCopy.settingSummary(fields: profile.overriddenFields, platformName: model.sourceLabel(profile.id.source))).accessibilityIdentifier(ax("settingSummary"))
                Button(profile.hasOverrides ? "恢复跟随" : "改为单独设置") {
                    model.perform { try store.setOverrides(!profile.hasOverrides, for: profile.id) }
                }.accessibilityIdentifier(ax("inheritance"))
                LabeledContent("当前音色", value: InheritanceCopy.currentVoice(source: store.voiceSource(of: profile), voice: LineupCatalog.voice(of: effectiveProfile).name, speakerName: speakerName)).accessibilityIdentifier(ax("currentVoice"))
                Text("音色、朗读方式、提示规则各自跟随或单独设置；改哪项只固定哪项。").font(Theme.Font.meta).foregroundStyle(.secondary)
                styleControls
                TextField("搜索音色", text: $query).labelsHidden().textFieldStyle(SonoriTextFieldStyle()).focused($searchField, equals: .voice).accessibilityIdentifier(ax("search"))
                SonoriDisclosure("选择音色", isExpanded: $choosingVoice) {
                    VoicePicker(entries: catalogEntries, current: LineupCatalog.voice(of: effectiveProfile), configured: Set(services.configured.map(\.rawValue)), identifier: AXID.child(AXID.lineupRow(profile.id.dragToken), "inspector"), query: query,
                                favorites: store.snapshot.favoriteVoices ?? [], select: choose, connect: { _ in connectProvider() },
                                preview: { entry in
                                    var preview = effectiveProfile; preview.overridesDefaults = true; preview.catalogVoice = entry.binding
                                    preview.voice = preview.voice.binding(entry.binding)
                                    player.preview(preview)
                                },
                                toggleFavorite: { entry in model.perform { try store.toggleFavorite(entry.binding) } },
                                resetQuery: { query = "" })
                }
                .accessibilityIdentifier(ax("voiceDisclosure"))
                .onChange(of: query) { _, _ in choosingVoice = true }
                Button("试听当前声音") { player.preview(profile) }.accessibilityIdentifier(ax("preview"))
                if let errorMessage {
                    EmptyState(title: "声音设置未完成", symbol: "exclamationmark.triangle", detail: errorMessage, identifier: ax("error")) {
                        Button("检查声音服务") { connectProvider() }.accessibilityIdentifier(ax("resolveError"))
                    }
                }
            }
            if profile.id.isPlatformSpeaker || profile.id.isProjectSpeaker {
                let sessions = store.mergedSessions(of: profile.id)
                Section("会话 · \(sessions.count)") {
                    Text(profile.id.isProjectSpeaker
                         ? "\(model.sourceLabel(profile.id.source)) 在这个项目里的会话都用它的音色和风格朗读。"
                         : Platform.named(profile.id.source)?.speakerPolicy == .project
                         ? "\(model.sourceLabel(profile.id.source)) 按项目分说话者；下面是认不出项目的会话。"
                         : "\(model.sourceLabel(profile.id.source)) 只有这一位说话者；下面的会话都用它的音色和风格朗读。").font(Theme.Font.body).foregroundStyle(.secondary)
                    // Shown inline, newest first: the list is the point of this section.
                    let recent = sessions.sorted { (model.latestReportDate($0.id) ?? $0.joinedAt ?? .distantPast) > (model.latestReportDate($1.id) ?? $1.joinedAt ?? .distantPast) }
                    ForEach(recent.prefix(8), id: \.id) { session in
                        Text(model.displayName(session)).font(Theme.Font.body).lineLimit(1).truncationMode(.middle)
                    }
                    if sessions.count > 8 {
                        SonoriDisclosure("其余 \(sessions.count - 8) 个会话") {
                            ForEach(recent.dropFirst(8).prefix(200), id: \.id) { session in
                                Text(model.displayName(session)).font(Theme.Font.body).lineLimit(1).truncationMode(.middle)
                            }
                        }.accessibilityIdentifier(ax("sessions"))
                    }
                }
            }
            Section("播报") {
                TextField("前缀语", text: Binding(get: { profile.prefix ?? "" }, set: { value in model.perform { try store.setPrefix(value, for: profile.id) } }), prompt: Text(SpeechPrefix.text(speaker: profile, preferences: store.announcements) ?? profile.name))
                    .accessibilityIdentifier(ax("prefix")).accessibilityHint("每条播报开头先说这句；留空按「播报」页的默认前缀语")
                Text("每条播报开头先说这句，便于盲听分辨。留空则按设置 › 播报的默认规则（现在是「\(store.announcements.prefixMode.label)」）。").font(Theme.Font.meta).foregroundStyle(.secondary)
                Toggle("新会话自我介绍", isOn: Binding(get: { profile.introducesSession ?? store.announcements.introducesSessions }, set: { value in model.perform { try store.setIntroducesSession(value, for: profile.id) } }))
                    .hitArea().accessibilityIdentifier(ax("introduce")).accessibilityValue((profile.introducesSession ?? store.announcements.introducesSessions) ? "已开启" : "已关闭")
                Text("第一次收到这个会话的回报时，先说「\(SpeechPrefix.introduction(name: profile.name, persona: PersonaLibrary.shared.catalog[effectiveProfile.voice.style ?? store.snapshot.persona]?.name, language: .chinese).trimmingCharacters(in: CharacterSet(charactersIn: "。 ")))」。").font(Theme.Font.meta).foregroundStyle(.secondary)
                if profile.introducesSession != nil {
                    Button("跟随全局设置") { model.perform { try store.setIntroducesSession(nil, for: profile.id) } }.accessibilityIdentifier(ax("introduceFollow"))
                }
            }
            Section("什么时候出声") {
                Picker("提示规则", selection: Binding(get: { effectiveProfile.milestoneRule.effectiveAnnouncement }, set: { value in updateRule { $0.announcement = value } })) {
                    ForEach(AnnouncementRule.allCases, id: \.self) { Text($0.label).tag($0) }
                }.accessibilityIdentifier(ax("rule"))
                TextField("关键词（逗号分隔）", text: Binding(get: { effectiveProfile.milestoneRule.keywords.joined(separator: ", ") }, set: { value in
                    updateRule { $0.keywords = value.components(separatedBy: CharacterSet(charactersIn: ",，")).map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty } }
                })).accessibilityIdentifier(ax("keywords")).disabled(effectiveProfile.milestoneRule.effectiveAnnouncement != .milestones)
            }
            Section("朗读方式") {
                Picker("内容", selection: readingBinding(\.summary)) { Text("读原文").tag(false); Text("读摘要").tag(true) }.accessibilityIdentifier(ax("readingMode"))
                Picker("语言", selection: readingBinding(\.language)) {
                    ForEach(ReadingLanguage.allCases, id: \.self) { Text($0.label).tag($0) }
                }.accessibilityIdentifier(ax("readingLanguage"))
                if !(effectiveProfile.reading ?? store.inheritedReading(for: profile.id.source)).language.accepts(effectiveProfile.voice.binding(effectiveProfile.catalogVoice).language, provider: effectiveProfile.voice.binding(effectiveProfile.catalogVoice).provider) {
                    Text("朗读语言与音色不兼容，请选择对应语言的音色。").foregroundStyle(.secondary).accessibilityIdentifier(ax("languageWarning"))
                }
            }
            Section {
                SonoriDisclosure("高级") {
                    Toggle("允许备用声音", isOn: Binding(get: { effectiveProfile.voice.allowsFallback }, set: { value in updateVoice { $0.allowsFallback = value } })).accessibilityIdentifier(ax("fallback")).accessibilityValue(effectiveProfile.voice.allowsFallback ? "已开启" : "已关闭").hitArea()
                    Text("云端失败后尝试 Edge，再尝试同语言系统声音。").font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("fallbackHelp"))
                    Toggle("钉住", isOn: Binding(get: { preferences.isPinned(profile.id) }, set: { preferences.setPinned($0, for: profile.id) })).accessibilityIdentifier(ax("pin")).accessibilityValue(preferences.isPinned(profile.id) ? "已钉住" : "未钉住").hitArea()
                    Text("钉住的说话者优先显示。").font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("pinHelp"))
                    LabeledContent("原始身份") { Text(LineupCatalog.identityTooltip(profile.id)).font(Theme.Font.body).foregroundStyle(.secondary).textSelection(.enabled) }.accessibilityIdentifier(ax("identity"))
                }.accessibilityIdentifier(ax("advanced"))
            }
        }.formStyle(.grouped).font(Theme.Font.body).controlSize(.regular).modifier(AccessibleMotion())
            .buttonStyle(RegularButtonStyle()).textFieldStyle(SonoriTextFieldStyle()).accessibilityIdentifier(ax("form"))
            .onExitCommand(perform: close)
            .onAppear { services.refresh() }
            .task {
                // Credentials load off the main thread now (#156); wait for them so
                // the Grok catalog still opens when a key is configured.
                await services.refreshNow()
                guard services.configured.contains(.grok) else { return }
                do {
                    let voices = try await services.grokVoices()
                    try Task.checkCancellation()
                    grokEntries = voices.map { voice in
                        LineupCatalog.Entry(binding: LineupVoice(provider: "grok", voiceID: voice.voiceID, name: voice.name, language: grokCatalogLanguage, model: GrokSpeechSynthesizer.defaultModel),
                            catalog: CatalogVoice(voice.voiceID, voice.name, category: "多语言"))
                    }
                } catch is CancellationError {} catch { errorMessage = "Grok 音色刷新失败 · " + VoiceServices.message(error) }
            }
    }
    /// Persona (voice + delivery note + summary wording), plus the speed and volume the player applies.
    @ViewBuilder private var styleControls: some View {
        let voice = effectiveProfile.voice.binding(effectiveProfile.catalogVoice)
        let provider = VoiceProvider(rawValue: voice.provider)
        let catalog = PersonaLibrary.shared.catalog
        let globalName = catalog[store.snapshot.persona]?.name ?? "标准"
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            Text("人设").font(Theme.Font.meta).fontWeight(.semibold).foregroundStyle(.secondary)
            PersonaChips(personas: catalog.personas, selection: catalog[voice.style]?.id ?? "", firstTitle: "跟随全局（\(globalName)）", identifier: ax("style")) { value in
                updateVoice { $0.style = value.isEmpty ? nil : value }
            }
            Text(voice.style == nil ? "跟随设置里的全局人设；在面板里一键切换时它会一起变。" : "这个说话者固定用「\(catalog[voice.style]?.name ?? "")」，换全局人设不影响它。").font(Theme.Font.meta).foregroundStyle(.secondary)
        }.padding(.vertical, Theme.Space.xs)
        if let provider, SpeechSynthesis.supportsStyle(provider) {
            if let language = PlaybackController.voiceLanguage(voice.language), let persona = catalog[voice.style ?? store.snapshot.persona] {
                if let styled = persona.delivery(for: provider, language: language).voice {
                    Text("「\(persona.name)」使用配套音色 \(styled.voice)，并改写摘要语气；标准时仍用上面的音色。").font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("styleNote"))
                } else if persona.tone(language) == nil {
                    Text("「\(persona.name)」没有写 \(language.rawValue) 的声线，只改写摘要语气。").font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("styleNote"))
                }
            }
        } else if voice.provider != "system" {
            Text("此声音服务不支持人设。").font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("styleNote"))
        }
        Slider(value: Binding(get: { effectiveProfile.voice.rate }, set: { value in updateVoice { $0.rate = value } }), in: 0.25...0.75) { Text("语速") }
            .accessibilityIdentifier(ax("rate"))
        Slider(value: Binding(get: { effectiveProfile.voice.volume }, set: { value in updateVoice { $0.volume = value } }), in: 0...1) { Text("音量") }
            .accessibilityIdentifier(ax("volume"))
    }
    // Each control sets only its own field (#238); the store ignores a choice equal to what is inherited.
    private func updateVoice(_ change: @escaping (inout VoiceProfile) -> Void) { model.perform { try store.adjustVoice(for: profile.id, change) } }
    private func updateRule(_ change: (inout MilestoneRule) -> Void) {
        var rule = effectiveProfile.milestoneRule; change(&rule)
        model.perform { try store.setMilestoneRule(rule, for: profile.id) }
    }
    private func readingBinding<Value>(_ keyPath: WritableKeyPath<ReadingSettings, Value>) -> Binding<Value> {
        Binding(get: { (effectiveProfile.reading ?? store.inheritedReading(for: profile.id.source))[keyPath: keyPath] }, set: { value in
            var reading = effectiveProfile.reading ?? store.inheritedReading(for: profile.id.source)
            reading[keyPath: keyPath] = value
            model.perform { try store.setReading(reading, for: profile.id) }
        })
    }
    private func choose(_ entry: LineupCatalog.Entry) {
        do {
            try model.voiceDirectory.ensureAvailable([entry.binding])
            try store.assignVoice(entry.binding, to: profile.id)
            errorMessage = nil
        } catch { errorMessage = error.localizedDescription }
    }
    private func ax(_ element: String) -> String {
        AXID.child(AXID.lineupRow(profile.id.dragToken), "inspector.\(element)")
    }
}
