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
    @State private var tab: VoiceFilter = .all
    /// Empty shows every provider.
    @State private var providerFilter = ""
    @Environment(\.openSettings) private var openSettings
    private func connectProvider() {
        ShellPreferences.shared.panel = .voices
        NSApp.setActivationPolicy(.regular)
        openSettings()
        NSApp.activate(ignoringOtherApps: true)
    }
    private var effectiveProfile: AgentProfile { store.resolvedProfile(profile) }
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
                LabeledContent("设置", value: profile.hasOverrides ? "单独设置" : "跟随 \(model.sourceLabel(profile.id.source)) 默认").accessibilityIdentifier(ax("settingSummary"))
                Button(profile.hasOverrides ? "恢复跟随" : "改为单独设置") {
                    model.perform { try store.setOverrides(!profile.hasOverrides, for: profile.id) }
                }.accessibilityIdentifier(ax("inheritance"))
                LabeledContent("当前音色", value: LineupCatalog.voice(of: effectiveProfile).name).accessibilityIdentifier(ax("currentVoice"))
                styleControls
                TextField("搜索音色", text: $query).labelsHidden().textFieldStyle(SonoriTextFieldStyle()).focused($searchField, equals: .voice).accessibilityIdentifier(ax("search"))
                Picker("音色筛选", selection: $tab) {
                    ForEach(VoiceFilter.allCases, id: \.self) { Text($0.title).tag($0) }
                }.accessibilityIdentifier(ax("voiceFilter"))
                Picker("声音服务", selection: $providerFilter) {
                    Text("全部").tag("")
                    ForEach(LineupCatalog.providers(in: catalogEntries), id: \.self) { Text(LineupCatalog.providerName($0)).tag($0) }
                }.accessibilityIdentifier(ax("providerFilter"))
                SonoriDisclosure("选择音色", isExpanded: $choosingVoice) {
                    let presentation = LineupCatalog.presentation(query: query, filter: tab, favorites: store.snapshot.favoriteVoices ?? [], configured: Set(services.configured.map(\.rawValue)), entries: providerFilter.isEmpty ? catalogEntries : catalogEntries.filter { $0.binding.provider == providerFilter })
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: Theme.Space.xs) {
                            ForEach(presentation.available, id: \.0) { name, rows in
                                SectionHeader(title: name).accessibilityIdentifier(AXID.child(ax("voiceSection"), name))
                                ForEach(rows) { entry in voiceRow(entry) }
                            }
                            ForEach(presentation.locked, id: \.0) { provider, _ in
                                Button("连接 \(LineupCatalog.providerName(provider))…") { connectProvider() }.accessibilityIdentifier(AXID.child(ax("connectProvider"), provider))
                            }
                            if presentation.available.isEmpty && presentation.locked.isEmpty {
                                EmptyState(title: "没有匹配音色", symbol: "magnifyingglass", detail: "调整搜索、语言或服务筛选。", identifier: ax("emptyVoices")) {
                                    Button("重置音色筛选") { query = ""; tab = .all; providerFilter = "" }.accessibilityIdentifier(ax("resetVoices"))
                                }
                            }
                        }
                    }.frame(height: Theme.Size.voiceListHeight)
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
            Section("什么时候出声") {
                Picker("提示规则", selection: Binding(get: { effectiveProfile.milestoneRule.effectiveAnnouncement }, set: { value in update { $0.milestoneRule.announcement = value } })) {
                    ForEach(AnnouncementRule.allCases, id: \.self) { Text($0.label).tag($0) }
                }.accessibilityIdentifier(ax("rule"))
                TextField("关键词（逗号分隔）", text: Binding(get: { effectiveProfile.milestoneRule.keywords.joined(separator: ", ") }, set: { value in
                    update { $0.milestoneRule.keywords = value.components(separatedBy: CharacterSet(charactersIn: ",，")).map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty } }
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
                    Toggle("允许备用声音", isOn: Binding(get: { effectiveProfile.voice.allowsFallback }, set: { value in update { $0.voice.allowsFallback = value } })).accessibilityIdentifier(ax("fallback")).accessibilityValue(effectiveProfile.voice.allowsFallback ? "已开启" : "已关闭").hitArea()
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
    /// VibeBuddy parity: presenter style (voice + delivery note + summary wording),
    /// plus the speed and volume the player already applies.
    @ViewBuilder private var styleControls: some View {
        let voice = effectiveProfile.voice.binding(effectiveProfile.catalogVoice)
        let provider = VoiceProvider(rawValue: voice.provider)
        if let provider, SpeechSynthesis.supportsStyle(provider) {
            Picker("播报风格", selection: Binding(get: { VoiceStyle(stored: voice.style) }, set: { value in
                update { $0.voice.style = value == .standard ? nil : value.rawValue }
            })) {
                ForEach(VoiceStyle.allCases, id: \.self) { Text($0.display).tag($0) }
            }.accessibilityIdentifier(ax("style"))
            if let language = PlaybackController.voiceLanguage(voice.language) {
                let style = VoiceStyle(stored: voice.style)
                if let styled = style.voice(for: provider, language: language) {
                    Text("此风格使用专属音色 \(styled.voice)，并改写摘要语气；标准风格仍用上面的音色。").font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("styleNote"))
                } else if style != .standard && style.persona(language) == nil {
                    Text("该语言暂无此风格的发音指令，仅按标准朗读。").font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("styleNote"))
                }
            }
        } else if voice.provider != "system" {
            Text("此声音服务不支持播报风格。").font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("styleNote"))
        }
        Slider(value: Binding(get: { effectiveProfile.voice.rate }, set: { value in update { $0.voice.rate = value } }), in: 0.25...0.75) { Text("语速") }
            .accessibilityIdentifier(ax("rate"))
        Slider(value: Binding(get: { effectiveProfile.voice.volume }, set: { value in update { $0.voice.volume = value } }), in: 0...1) { Text("音量") }
            .accessibilityIdentifier(ax("volume"))
    }
    private func update(_ change: (inout AgentProfile) -> Void) {
        model.perform {
            var value = effectiveProfile
            change(&value); value.overridesDefaults = true
            try store.save(value)
        }
    }
    private func readingBinding<Value>(_ keyPath: WritableKeyPath<ReadingSettings, Value>) -> Binding<Value> {
        Binding(get: { (effectiveProfile.reading ?? store.inheritedReading(for: profile.id.source))[keyPath: keyPath] }, set: { value in
            update { profile in
                var reading = profile.reading ?? store.inheritedReading(for: profile.id.source)
                reading[keyPath: keyPath] = value; profile.reading = reading
            }
        })
    }
    private func voiceRow(_ entry: LineupCatalog.Entry) -> some View {
        let identifier = AXID.child(ax("voices"), entry.id)
        let isCurrent = LineupCatalog.voice(of: effectiveProfile).id == entry.id
        let favorite = (store.snapshot.favoriteVoices ?? []).contains(entry.id)
        return SonoriActionRow(identifier: identifier, title: "选择 \(entry.binding.name)", selected: isCurrent, value: isCurrent ? "当前音色" : favorite ? "已收藏" : "未收藏", activate: {
            if services.available(entry.binding.provider) {
                do {
                    try model.voiceDirectory.ensureAvailable([entry.binding])
                    try store.assignVoice(entry.binding, to: profile.id)
                    errorMessage = nil
                } catch { errorMessage = error.localizedDescription }
            } else { connectProvider() }
        }, actions: [
            SonoriRowAction(id: AXID.child(identifier, "favorite"), title: "\(favorite ? "取消收藏" : "收藏") \(entry.binding.name)", symbol: favorite ? "star.fill" : "star") {
                model.perform { try store.toggleFavorite(entry.binding) }
            },
            SonoriRowAction(id: AXID.child(identifier, "preview"), title: "试听 \(entry.binding.name)", symbol: "play.circle", enabled: services.available(entry.binding.provider)) {
                var preview = effectiveProfile; preview.overridesDefaults = true; preview.catalogVoice = entry.binding
                preview.voice = preview.voice.binding(entry.binding)
                player.preview(preview)
            }
        ]) {
            BrandTile(mark: .provider(entry.binding.provider), size: Theme.Size.tileInline)
            VStack(alignment: .leading, spacing: Theme.Space.xs) {
                Text(entry.binding.name).font(Theme.Font.body)
                Text(LineupCatalog.providerName(entry.binding.provider)).font(Theme.Font.body).foregroundStyle(.secondary)
            }
        }.accessibilityValue(isCurrent ? "当前音色" : favorite ? "已收藏" : "未选择")
    }
    private func ax(_ element: String) -> String {
        AXID.child(AXID.lineupRow(profile.id.dragToken), "inspector.\(element)")
    }
}
