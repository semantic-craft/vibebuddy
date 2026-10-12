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
    @State private var catalogEntries = LineupCatalog.entries
    @State private var errorMessage: String?
    @State private var choosingVoice = false
    @ObservedObject private var preferences = ShellPreferences.shared
    @State private var query = ""
    @State private var tab: VoiceFilter = .all
    @Environment(\.openSettings) private var openSettings
    private func connectProvider() {
        ShellPreferences.shared.panel = .voices
        NSApp.setActivationPolicy(.regular)
        openSettings()
        NSApp.activate(ignoringOtherApps: true)
    }
    private var effectiveProfile: AgentProfile { store.resolvedProfile(profile) }
    var body: some View {
        Form {
            Section {
                HStack(spacing: 8) {
                    PlatformBadge(source: profile.id.source)
                    TextField("名称", text: Binding(get: { profile.name }, set: { name in
                        model.perform { try store.editAgent(profile.id, name: name, avatar: profile.avatar, department: profile.department) }
                    }))
                    Button("完成", action: close)
                }
            }
            Section("声音") {
                LabeledContent("设置", value: profile.hasOverrides ? "单独设置" : "跟随 \(model.sourceLabel(profile.id.source)) 默认")
                Button(profile.hasOverrides ? "恢复跟随" : "改为单独设置") {
                    model.perform { try store.setOverrides(!profile.hasOverrides, for: profile.id) }
                }
                LabeledContent("当前音色", value: LineupCatalog.voice(of: effectiveProfile).name)
                TextField("搜索音色", text: $query).labelsHidden().textFieldStyle(.roundedBorder).focused($searchField, equals: .voice)
                Picker("音色筛选", selection: $tab) {
                    ForEach(VoiceFilter.allCases.filter { $0 != .presets }, id: \.self) { Text($0.title).tag($0) }
                }
                DisclosureGroup("选择音色", isExpanded: $choosingVoice) {
                    let presentation = LineupCatalog.presentation(query: query, filter: tab, favorites: store.snapshot.favoriteVoices ?? [], configured: Set(services.configured.map(\.rawValue)), entries: catalogEntries)
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 4) {
                            ForEach(presentation.available, id: \.0) { name, rows in
                                Text(name).font(.body).foregroundStyle(.secondary)
                                ForEach(rows) { entry in voiceRow(entry) }
                            }
                            ForEach(presentation.locked, id: \.0) { provider, _ in
                                Button("连接 \(LineupCatalog.providerName(provider))…") { connectProvider() }
                            }
                            if presentation.available.isEmpty && presentation.locked.isEmpty { Text("没有匹配音色") }
                        }
                    }.frame(height: 220)
                }
                .onChange(of: query) { _, _ in choosingVoice = true }
                Button("试听当前声音") { player.preview(profile) }
                if let errorMessage { Text(errorMessage).font(.body).foregroundStyle(.orange) }
            }
            Section("什么时候出声") {
                Picker("提示规则", selection: Binding(get: { effectiveProfile.milestoneRule.effectiveAnnouncement }, set: { value in update { $0.milestoneRule.announcement = value } })) {
                    ForEach(AnnouncementRule.allCases, id: \.self) { Text($0.label).tag($0) }
                }
                TextField("关键词（逗号分隔）", text: Binding(get: { effectiveProfile.milestoneRule.keywords.joined(separator: ", ") }, set: { value in
                    update { $0.milestoneRule.keywords = value.components(separatedBy: CharacterSet(charactersIn: ",，")).map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty } }
                })).disabled(effectiveProfile.milestoneRule.effectiveAnnouncement != .milestones)
            }
            Section("朗读方式") {
                Picker("内容", selection: readingBinding(\.summary)) { Text("读原文").tag(false); Text("读摘要").tag(true) }
                Picker("语言", selection: readingBinding(\.language)) {
                    ForEach(ReadingLanguage.allCases, id: \.self) { Text($0.label).tag($0) }
                }
                if !(effectiveProfile.reading ?? store.inheritedReading(for: profile.id.source)).language.accepts(effectiveProfile.voice.language) {
                    Text("朗读语言与音色不兼容，请选择对应语言的音色。").foregroundStyle(.orange)
                }
            }
            Section {
                DisclosureGroup("高级") {
                    Toggle("允许备用声音", isOn: Binding(get: { effectiveProfile.voice.allowsFallback }, set: { value in update { $0.voice.allowsFallback = value } }))
                    Text("云端失败后尝试 Edge，再尝试同语言系统声音。").font(.body).foregroundStyle(.secondary)
                    Toggle("钉住", isOn: Binding(get: { preferences.isPinned(profile.id) }, set: { preferences.setPinned($0, for: profile.id) }))
                    Text("钉住的说话者优先显示。").font(.body).foregroundStyle(.secondary)
                    LabeledContent("原始身份") { Text(LineupCatalog.identityTooltip(profile.id)).font(.body).foregroundStyle(.secondary).textSelection(.enabled) }
                }
            }
            Text(player.status).font(.body).foregroundStyle(.secondary)
        }.formStyle(.grouped).font(.body).controlSize(.regular)
            .onExitCommand(perform: close)
            .onAppear { catalogEntries = LineupCatalog.entries; services.refresh(); searchField = .voice }
            .task {
                guard services.configured.contains(.grok) else { return }
                do {
                    let voices = try await services.grokVoices()
                    try Task.checkCancellation()
                    catalogEntries.removeAll { $0.binding.provider == "grok" }
                    catalogEntries += voices.map { voice in
                        LineupCatalog.Entry(binding: LineupVoice(provider: "grok", voiceID: voice.voiceID, name: voice.name, language: "zh-CN", model: GrokSpeechSynthesizer.defaultModel),
                            catalog: CatalogVoice(voice.voiceID, voice.name, category: "多语言"))
                    }
                } catch is CancellationError {} catch { errorMessage = "Grok 音色刷新失败 · " + VoiceServices.message(error) }
            }
            .onReceive(NotificationCenter.default.publisher(for: AVSpeechSynthesizer.availableVoicesDidChangeNotification).receive(on: RunLoop.main)) { _ in catalogEntries = LineupCatalog.entries }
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
        HStack(spacing: 8) {
            Button { model.perform { try store.toggleFavorite(entry.binding) } } label: {
                Image(systemName: (store.snapshot.favoriteVoices ?? []).contains(entry.id) ? "star.fill" : "star").lineupIconTarget()
            }.buttonStyle(.plain).foregroundStyle((store.snapshot.favoriteVoices ?? []).contains(entry.id) ? Color.accentColor : Color.secondary)
                .accessibilityLabel("收藏 \(entry.binding.name)")
                .accessibilityValue((store.snapshot.favoriteVoices ?? []).contains(entry.id) ? "已收藏" : "未收藏")
            Button {
                if services.available(entry.binding.provider) {
                    do {
                        try LineupCatalog.ensureAvailable([entry.binding])
                        try store.assignVoice(entry.binding, to: profile.id)
                        errorMessage = nil
                    } catch { errorMessage = error.localizedDescription }
                }
                else { connectProvider() }
            } label: {
                VStack(alignment: .leading, spacing: 4) {
                    Text(entry.binding.name).fontWeight(.medium)
                    Text(LineupCatalog.providerName(entry.binding.provider) + (entry.selectable ? " · 免 Key" : services.available(entry.binding.provider) ? " · 已连接" : " · 需要 Key")).font(.body).foregroundStyle(.secondary)
                }.frame(maxWidth: .infinity, minHeight: 28, alignment: .leading).contentShape(Rectangle())
            }.buttonStyle(.plain).foregroundStyle(services.available(entry.binding.provider) ? .primary : .secondary)
                .accessibilityValue(LineupCatalog.voice(of: effectiveProfile).id == entry.id ? "当前音色" : "未选择")
            Button {
                var preview = effectiveProfile; preview.overridesDefaults = true; preview.catalogVoice = entry.binding
                preview.voice = preview.voice.binding(entry.binding)
                player.preview(preview)
            } label: { Image(systemName: "play.circle").lineupIconTarget() }
                .buttonStyle(.plain).disabled(!services.available(entry.binding.provider)).help("试听").accessibilityLabel("试听 \(entry.binding.name)")
            if LineupCatalog.voice(of: effectiveProfile).id == entry.id { Image(systemName: "checkmark").foregroundStyle(.tint).accessibilityLabel("当前音色").accessibilityValue(entry.binding.name) }
        }.lineupRowSurface()
    }
}
