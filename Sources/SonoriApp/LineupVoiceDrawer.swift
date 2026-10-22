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
    /// The custom direction while it is being typed; saved on commit, not per keystroke.
    @State private var cueDraft: String?
    /// The quick preset whose confirmation block is open (#264); nothing is written until 「应用」.
    @State private var pendingPreset: QuickPreset?
    @State private var tab: DrawerTab = .voice
    /// The one combination row shown open; the others show only their current value.
    @State private var expandedField: ComboField? = .voice
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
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
                Text(profile.id.isProjectSpeaker
                     ? "项目声音 · 应用于 \(model.sourceLabel(profile.id.source)) 在此项目中的所有对话；不能为单个对话另选音色。"
                     : "平台声音 · 用于此平台的默认播报；项目可另行自定义。")
                    .font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("scope"))
                Picker("分段", selection: $tab) {
                    ForEach(tabs, id: \.self) { Text($0.label).tag($0) }
                }.pickerStyle(.segmented).labelsHidden().accessibilityIdentifier(ax("tabs"))
            }
            switch tab {
            case .voice:
                presetSection
                comboSection
                sampleSection
            case .announcement:
                announcementSections
            case .sessions:
                sessionsSection
            case .advanced:
                advancedSection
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

    // MARK: 分段: 声音 / 播报 / 对话 / 高级, so one screen holds one kind of decision.
    enum DrawerTab: CaseIterable {
        case voice, announcement, sessions, advanced
        var label: String { switch self { case .voice: "声音"; case .announcement: "播报"; case .sessions: "对话"; case .advanced: "高级" } }
    }
    /// 对话 exists only for speakers that gather sessions.
    private var tabs: [DrawerTab] { DrawerTab.allCases.filter { $0 != .sessions || hasSessions } }
    private var hasSessions: Bool { profile.id.isPlatformSpeaker || profile.id.isProjectSpeaker }
    @ViewBuilder private var sessionsSection: some View {
        if hasSessions {
            let sessions = store.mergedSessions(of: profile.id)
            Section("使用此声音的对话 · \(sessions.count)") {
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
    }
    @ViewBuilder private var announcementSections: some View {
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
    }
    @ViewBuilder private var advancedSection: some View {
        Section("高级") {
            Toggle("允许备用声音", isOn: Binding(get: { effectiveProfile.voice.allowsFallback }, set: { value in updateVoice { $0.allowsFallback = value } })).accessibilityIdentifier(ax("fallback")).accessibilityValue(effectiveProfile.voice.allowsFallback ? "已开启" : "已关闭").hitArea()
            Text("云端失败后尝试 Edge，再尝试同语言系统声音。").font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("fallbackHelp"))
            Toggle("钉住", isOn: Binding(get: { preferences.isPinned(profile.id) }, set: { preferences.setPinned($0, for: profile.id) })).accessibilityIdentifier(ax("pin")).accessibilityValue(preferences.isPinned(profile.id) ? "已钉住" : "未钉住").hitArea()
            Text("钉住的说话者优先显示。").font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("pinHelp"))
            LabeledContent("原始身份") { Text(LineupCatalog.identityTooltip(profile.id)).font(Theme.Font.body).foregroundStyle(.secondary).textSelection(.enabled) }.accessibilityIdentifier(ax("identity"))
        }.accessibilityIdentifier(ax("advanced"))
    }
    private var catalog: PersonaCatalog { PersonaLibrary.shared.catalog }
    private var presets: [QuickPreset] { QuickPreset.catalog(personas: catalog) }
    private var currentPreset: QuickPreset? { QuickPreset.named(profile.presetID, personas: catalog) }
    /// nil while this speaker reads the original: the shape does not apply.
    private var globalShape: ContentStyle? { effectiveReading.summary ? store.contentStyle.configuration.style : nil }
    private var effectiveReading: ReadingSettings { effectiveProfile.reading ?? store.inheritedReading(for: profile.id.source) }
    private func source(_ field: ComboField) -> ComboSource { profile.comboSource(field, preset: currentPreset, globalShape: globalShape) }
    private func reveal(_ change: @escaping () -> Void) {
        withAnimation(Theme.Motion.or(Theme.Motion.reveal, reduce: reduceMotion), change)
    }

    // MARK: 快捷预设 (#264): a one-time form fill, confirmed before anything is written.
    @ViewBuilder private var presetSection: some View {
        Section("快捷预设（可选）") {
            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: Theme.Space.sm) {
                ForEach(presets) { preset in
                    // A card is a form fill, not a radio choice (#320): no selected state, a 「填入」
                    // affordance, and 「上次填入」 on the card the combination came from.
                    let pending = pendingPreset?.id == preset.id
                    let last = profile.presetID == preset.id
                    Button {
                        reveal { pendingPreset = pending ? nil : preset }
                    } label: {
                        HStack(alignment: .top, spacing: Theme.Space.sm) {
                            VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                                HStack(spacing: Theme.Space.xs) {
                                    Text(preset.name).font(Theme.Font.emphasis).foregroundStyle(.primary)
                                    if last { CardTag(title: "上次填入") }
                                }
                                Text(preset.description).font(Theme.Font.meta).foregroundStyle(.secondary).lineLimit(2).multilineTextAlignment(.leading)
                            }.frame(maxWidth: .infinity, alignment: .leading)
                            Text(pending ? "待确认" : "填入").font(Theme.Font.meta).fontWeight(.medium).lineLimit(1)
                                .padding(.horizontal, Theme.Space.sm).padding(.vertical, Theme.Space.xxs)
                                .foregroundStyle(pending ? Color.white : Color.accentColor)
                                .background(pending ? Color.accentColor : Color.accentColor.opacity(Theme.Opacity.selected), in: Capsule())
                                .accessibilityHidden(true)
                        }
                    }
                    .buttonStyle(PresetCardStyle(selected: pending))
                    .accessibilityLabel("填入预设 \(preset.name)").accessibilityHint(preset.description)
                    .accessibilityValue(pending ? "待确认" : last ? "上次填入" : "")
                    .accessibilityIdentifier(ax("preset.\(preset.id)"))
                }
            }.accessibilityElement(children: .contain).accessibilityIdentifier(ax("preset"))
            if let preset = pendingPreset {
                presetConfirmation(store.quickPresetPlan(preset, for: profile, voiceName: { LineupCatalog.voice(of: $0).name }))
                    .transition(.opacity)
            }
            Text("预设只是一次性填表；填完每一项仍可单独改。").font(Theme.Font.meta).foregroundStyle(.secondary)
        }
    }
    @ViewBuilder private func presetConfirmation(_ plan: QuickPresetPlan) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            Text("应用「\(plan.preset.name)」会改这些").font(Theme.Font.headline)
            ForEach(plan.items, id: \.field) { item in
                VStack(alignment: .leading, spacing: Theme.Space.none) {
                    if let after = item.after {
                        Text("\(item.field.label)：\(item.before) → \(after)").font(Theme.Font.body)
                    } else {
                        Text("\(item.field.label)：保持「\(item.before)」").font(Theme.Font.body).foregroundStyle(.secondary)
                    }
                    if let note = item.note { Text(note).font(Theme.Font.meta).foregroundStyle(.secondary) }
                }.accessibilityElement(children: .combine).accessibilityIdentifier(ax("preset.confirm.\(item.field.rawValue)"))
            }
            HStack(spacing: Theme.Space.sm) {
                Button("取消") { reveal { pendingPreset = nil } }.accessibilityIdentifier(ax("preset.cancel"))
                Button("应用") {
                    // The block closes only when the write went through; a failure shows in the notice and keeps it open.
                    do { try store.applyQuickPreset(plan, to: profile.id); reveal { pendingPreset = nil } }
                    catch { model.perform { throw error } }
                }.buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction).accessibilityIdentifier(ax("preset.apply"))
            }
        }.padding(Theme.Space.sm)
            .background(Theme.Surface.card, in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
            .accessibilityElement(children: .contain).accessibilityIdentifier(ax("preset.confirm"))
    }

    // MARK: 当前组合: four rows, each with its selector and where it came from.
    @ViewBuilder private var comboSection: some View {
        let voice = effectiveProfile.voice.binding(effectiveProfile.catalogVoice)
        Section {
            if profile.id.isPlatformSpeaker {
                Text("平台音色与设置 › 平台同步，跟随平台的项目会一起更新。").font(Theme.Font.meta).foregroundStyle(.secondary)
            } else {
                LabeledContent("设置", value: InheritanceCopy.settingSummary(fields: profile.overriddenFields, platformName: model.sourceLabel(profile.id.source))).accessibilityIdentifier(ax("settingSummary"))
                Text("默认跟随平台声音；改哪项只固定哪项。人设跟随全局，演绎跟随人设。").font(Theme.Font.meta).foregroundStyle(.secondary)
            }
            let globalName = catalog[store.snapshot.persona]?.name ?? "标准"
            comboRow(.persona, value: catalog[voice.style]?.name ?? "跟随全局（\(globalName)）") {
                PersonaChips(personas: catalog.personas, selection: catalog[voice.style]?.id ?? "", firstTitle: "跟随全局（\(globalName)）", identifier: ax("style")) { value in
                    updateVoice { $0.style = value.isEmpty ? nil : value }
                }
                Text(voice.style == nil ? "跟随设置里的全局人设；在面板里一键切换时它会一起变。" : "这个说话者固定用「\(catalog[voice.style]?.name ?? "")」，换全局人设不影响它。").font(Theme.Font.meta).foregroundStyle(.secondary)
            }
            comboRow(.shape, value: effectiveReading.summary ? store.contentStyle.configuration.style.label : "读原文") { shapeControls }
            comboRow(.voice, value: LineupCatalog.voice(of: effectiveProfile).name) {
                LabeledContent("当前音色", value: InheritanceCopy.currentVoice(source: store.voiceSource(of: profile), voice: LineupCatalog.voice(of: effectiveProfile).name, speakerName: speakerName, isPlatformSpeaker: profile.id.isPlatformSpeaker)).accessibilityIdentifier(ax("currentVoice"))
                if profile.id.isPlatformSpeaker || profile.overridesVoice {
                    Button(profile.id.isPlatformSpeaker ? "使用全局系统声音" : "跟随平台声音") {
                        model.perform { try store.followPlatformVoice(for: profile.id) }
                    }.accessibilityIdentifier(ax("followVoice"))
                }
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
            }
            comboRow(.delivery, value: voice.delivery == DeliveryPreset.customID ? "自定义指令" : DeliveryCatalog[voice.delivery]?.name ?? "跟随人设") { deliveryControls(voice) }
            Text(PersonaFeedback.describe(profile: effectiveProfile, store: store, catalog: catalog))
                .font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(ax("styleNote"))
            Slider(value: Binding(get: { effectiveProfile.voice.rate }, set: { value in updateVoice { $0.rate = value } }), in: 0.25...0.75) { Text("语速") }
                .accessibilityIdentifier(ax("rate"))
            Slider(value: Binding(get: { effectiveProfile.voice.volume }, set: { value in updateVoice { $0.volume = value } }), in: 0...1) { Text("音量") }
                .accessibilityIdentifier(ax("volume"))
            if let errorMessage {
                EmptyState(title: "声音设置未完成", symbol: "exclamationmark.triangle", detail: errorMessage, identifier: ax("error")) {
                    Button("检查声音服务") { connectProvider() }.accessibilityIdentifier(ax("resolveError"))
                }
            }
        } header: {
            HStack(alignment: .firstTextBaseline) {
                Text(currentPreset.map { $0.id == profile.presetID } == true
                     ? "当前组合 · 来自 \(profile.comboTitle(preset: currentPreset, globalShape: globalShape))" : "当前组合 · 自定")
                    .accessibilityIdentifier(ax("combo.title"))
                Spacer()
                if profile.hasOverrides {
                    Button(profile.id.isPlatformSpeaker ? "恢复人设、演绎与朗读默认" : "恢复默认（人设跟随全局）") {
                        model.perform { try store.setOverrides(false, for: profile.id) }
                    }.buttonStyle(.link).font(Theme.Font.meta).accessibilityIdentifier(ax("inheritance"))
                }
            }
        }
    }
    /// 「标签 ··· 来源角标」 above the field's own selector.
    /// Collapsed it reads 「标签  当前值  来源角标 ›」 and the whole line is the button; one row is
    /// open at a time. Not a DisclosureGroup: the voice row nests one, and nested groups fought over AXPress.
    @ViewBuilder private func comboRow<Content: View>(_ field: ComboField, value: String, @ViewBuilder content: () -> Content) -> some View {
        let open = expandedField == field
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            HStack(spacing: Theme.Space.sm) {
                Button { reveal { expandedField = open ? nil : field } } label: {
                    HStack(spacing: Theme.Space.sm) {
                        Image(systemName: "chevron.right").font(Theme.Font.meta.weight(.semibold)).foregroundStyle(.secondary)
                            .rotationEffect(.degrees(open ? 90 : 0)).accessibilityHidden(true)
                        Text(field.label).font(Theme.Font.emphasis).foregroundStyle(.primary)
                        Spacer(minLength: Theme.Space.sm)
                        Text(value).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                    }.contentShape(Rectangle()).hitArea()
                }.buttonStyle(.plain)
                    .accessibilityLabel("\(field.label)：\(value)").accessibilityValue(open ? "已展开" : "已收起")
                    .accessibilityHint(open ? "收起" : "展开选择").accessibilityIdentifier(ax("combo.\(field.rawValue).toggle"))
                SourceBadge(source: source(field)).accessibilityIdentifier(ax("combo.\(field.rawValue).source"))
            }
            if open { content() }
        }.padding(.vertical, Theme.Space.xxs)
            .accessibilityElement(children: .contain).accessibilityIdentifier(ax("combo.\(field.rawValue)"))
    }
    /// 播报内容 (#262, global) plus this speaker's 「读原文」; 自定义 needs its preference written in settings first.
    @ViewBuilder private var shapeControls: some View {
        let reading = effectiveReading
        let configuration = store.contentStyle.configuration
        let shapes: [ContentStyle] = ContentStyle.allCases.filter { $0 != .custom || !configuration.customPrompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        ChipFlow {
            ForEach(shapes, id: \.self) { shape in
                Chip(title: shape.label, selected: reading.summary && configuration.style == shape, identifier: ax("shape.\(shape.rawValue)")) { setShape(shape) }
            }
            Chip(title: "读原文", selected: !reading.summary, identifier: ax("shape.original")) {
                var value = reading; value.summary = false
                model.perform { try store.setReading(value, for: profile.id) }
            }
        }.accessibilityElement(children: .contain).accessibilityIdentifier(ax("shape"))
        Text(reading.summary ? "\(configuration.style.help) 中日韩最多 \(configuration.style.limits.cjk) 字。全局偏好：所有读摘要的说话者一起变（设置 › 声音与摘要）。"
             : "这个说话者读原文，不改写、不限长度；人设只管声线。").font(Theme.Font.meta).foregroundStyle(.secondary)
        if configuration.customPrompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            Text("「自定义」要先在设置 › 声音与摘要写下表达偏好。").font(Theme.Font.meta).foregroundStyle(.secondary)
        }
    }
    private func setShape(_ shape: ContentStyle) {
        model.perform {
            var configuration = store.contentStyle.configuration
            if configuration.style != shape { configuration.style = shape; try store.contentStyle.save(configuration) }
            let reading = effectiveReading
            if !reading.summary { var value = reading; value.summary = true; try store.setReading(value, for: profile.id) }
        }
    }

    // MARK: 这条回报会这样播: the persona words it, the shape structures it, the voice and delivery perform it.
    /// The voice as playback resolves it: bound to the catalog entry, in the reading language, with the global persona when following.
    private var sampleVoice: VoiceProfile {
        var voice = effectiveProfile.voice.binding(effectiveProfile.catalogVoice).forReading(effectiveReading.language)
        if voice.style == nil { voice.style = store.snapshot.persona }
        return voice
    }
    @ViewBuilder private var sampleSection: some View {
        let reading = effectiveReading
        let voice = sampleVoice
        let persona = catalog[voice.style]
        let shape = globalShape
        let rendering = ComboSample.render(persona: persona?.id, shape: shape)
        let resolution = PersonaResolution(voice: voice, reading: reading, catalog: catalog, qwenUseIntl: store.snapshot.voiceProviderSettings?["qwen"]?.qwenUseIntl ?? false)
        Section("这条回报会这样播") {
            VStack(alignment: .leading, spacing: Theme.Space.sm) {
                HStack(alignment: .firstTextBaseline) {
                    Text("示例回报 · 手写示意").font(Theme.Font.meta).foregroundStyle(.secondary)
                    Spacer()
                    Text(rendering.limit.map { "\(rendering.count) 字 · 目标 ≤ \($0) 字" } ?? "读原文 · \(rendering.count) 字")
                        .font(Theme.Font.meta).foregroundStyle(.secondary).monospacedDigit().accessibilityIdentifier(ax("sample.count"))
                }
                Text(rendering.text).font(Theme.Font.body).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                    .id(rendering.text).transition(.opacity).accessibilityIdentifier(ax("sample.text"))
                    .animation(Theme.Motion.or(Theme.Motion.reveal, reduce: reduceMotion), value: rendering.text)
                let preview = SpeakerPreview(profile: profile, player: player, model: model)
                Button(preview.title("试听当前组合")) { preview.toggle() }.accessibilityIdentifier(ax("preview"))
                    .accessibilityHint(preview.isPlaying ? "停止这次试听" : "和正式播报同一套人设、音色与演绎解析")
                Text(ComboSample.instructionLine(resolution: resolution, voice: voice)).font(Theme.Font.meta).foregroundStyle(.secondary).textSelection(.enabled).accessibilityIdentifier(ax("sample.instruction"))
                Text("speaker 保持「\(LineupCatalog.voice(of: effectiveProfile).name)」").font(Theme.Font.meta).foregroundStyle(.secondary).accessibilityIdentifier(ax("sample.speaker"))
                Text(shape == nil ? "读原文：正文不改写，人设「\(persona?.name ?? "标准")」只管声线。"
                     : rendering.standardWording ? "「\(persona?.name ?? "")」没有手写示例，这里按标准措辞示意；结构来自「\(shape?.label ?? "")」。示例是手写的，不是模型实时生成。"
                     : "措辞来自人设「\(persona?.name ?? "标准")」，结构来自「\(shape?.label ?? "")」，二者互不影响。示例是手写的，不是模型实时生成。").font(Theme.Font.meta).foregroundStyle(.secondary).accessibilityIdentifier(ax("sample.rule"))
            }.padding(Theme.Space.sm)
                .background(Theme.Surface.card, in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
                .accessibilityElement(children: .contain).accessibilityIdentifier(ax("sample"))
        }
    }
    /// Delivery (#261): how the chosen voice performs, independent of the persona and the voice.
    @ViewBuilder private func deliveryControls(_ voice: VoiceProfile) -> some View {
        let capability = DeliveryCapability.of(voice: voice)
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            ChipFlow {
                Chip(title: "跟随人设", selected: voice.delivery == nil, identifier: ax("delivery.none")) { updateVoice { $0.delivery = nil; $0.deliveryCue = nil } }
                ForEach(DeliveryCatalog.presets) { preset in
                    Chip(title: preset.name, selected: voice.delivery == preset.id, identifier: ax("delivery.\(preset.id)")) { updateVoice { $0.delivery = preset.id; $0.deliveryCue = nil } }
                }
                Chip(title: "自定义指令", selected: voice.delivery == DeliveryPreset.customID, identifier: ax("delivery.custom")) { updateVoice { $0.delivery = DeliveryPreset.customID } }
            }.accessibilityElement(children: .contain).accessibilityIdentifier(ax("delivery"))
            if voice.delivery == DeliveryPreset.customID {
                TextField("", text: Binding(get: { cueDraft ?? voice.deliveryCue ?? "" }, set: { cueDraft = String($0.prefix(DeliveryPreset.customCueLimit)) }),
                          prompt: Text("例：像资深同事汇报，不急不躁（最多 \(DeliveryPreset.customCueLimit) 字）"))
                    .textFieldStyle(.roundedBorder).accessibilityLabel("自定义语气指令").accessibilityIdentifier(ax("deliveryCue"))
                    .onSubmit(commitCue).onDisappear(perform: commitCue)
            }
            // A vendor that performs nothing gets only the limitation line, never a claim of effect.
            if capability != .none {
                Text(voice.delivery == nil ? "用人设文件里的声线和语速音高。换人设、换音色都不动这里。"
                     : DeliveryCatalog[voice.delivery]?.description ?? "指令原样发给声音服务，放在正文前面。")
                    .font(Theme.Font.meta).foregroundStyle(.secondary)
            }
            if let limitation = capability.limitation(provider: voice.provider) {
                Label(limitation, systemImage: "info.circle").font(Theme.Font.meta).foregroundStyle(.secondary).accessibilityIdentifier(ax("deliveryLimit"))
            }
            if capability != .none { compareRow(voice, capability: capability) }
        }
    }
    private func compareChip(title: String, label: String, delivery: String?, selected: Bool, identifier: String) -> some View {
        let preview = SpeakerPreview(profile: profile, player: player, model: model, delivery: delivery)
        return Chip(title: preview.title(title), symbol: preview.isPlaying ? "stop.fill" : nil, selected: selected, identifier: identifier) { preview.toggle() }
            .accessibilityLabel(preview.isPlaying ? "停止试听\(label)" : "试听\(label)")
    }
    /// 对比试听 (#263): same line, same voice, same persona; only the direction differs. The
    /// saved choice is highlighted and nothing is written.
    @ViewBuilder private func compareRow(_ voice: VoiceProfile, capability: DeliveryCapability) -> some View {
        let isCustom = voice.delivery == DeliveryPreset.customID
        let current = isCustom ? "自定义指令" : DeliveryCatalog[voice.delivery]?.name ?? "跟随人设"
        Text("对比试听 · 当前：\(current)").font(Theme.Font.meta).foregroundStyle(.secondary).accessibilityIdentifier(ax("compareCurrent"))
        // The chip whose audition plays reads 「停止」 and stops it (#321); the saved choice stays highlighted.
        ChipFlow {
            compareChip(title: "跟随人设", label: "跟随人设的演绎", delivery: "", selected: voice.delivery == nil, identifier: ax("compare.none"))
            ForEach(DeliveryCatalog.presets) { preset in
                compareChip(title: preset.name, label: "「\(preset.name)」演绎", delivery: preset.id, selected: voice.delivery == preset.id, identifier: ax("compare.\(preset.id)"))
            }
            if isCustom {
                compareChip(title: "自定义指令", label: "自定义指令演绎", delivery: nil, selected: true, identifier: ax("compare.custom"))
            }
        }.accessibilityElement(children: .contain).accessibilityIdentifier(ax("compare"))
        Text(capability == .prosodyOnly ? "点一个就用同一句、同一音色试听；这个服务只换语速和音高，不换语气。不改保存的选择。"
             : "点一个就用同一句、同一音色试听那种演绎；不改保存的选择。").font(Theme.Font.meta).foregroundStyle(.secondary)
    }
    private func commitCue() {
        guard let draft = cueDraft else { return }
        cueDraft = nil
        updateVoice { $0.deliveryCue = draft }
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
