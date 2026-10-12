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
    @State private var showReadingSettings = false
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
        VStack(alignment: .leading, spacing: 12) {
            HStack { PlatformBadge(source: profile.id.source); Text("\(model.displayName(profile)) · 声音").font(.headline); Spacer(); Button("完成", action: close) }
                .help(LineupCatalog.identityTooltip(profile.id))
            HStack {
                Text(profile.hasOverrides ? "单独设置" : "跟随 \(model.sourceLabel(profile.id.source)) 默认")
                    .font(.callout)
                Spacer()
                Button(profile.hasOverrides ? "恢复跟随" : "改为单独设置") {
                    model.perform { try store.setOverrides(!profile.hasOverrides, for: profile.id) }
                }
            }
            HStack {
                Text("朗读语言：\((effectiveProfile.reading ?? ReadingSettings()).language.label)").font(.caption)
                Spacer()
                Button("调整朗读设置…") { showReadingSettings = true }.font(.caption)
            }
            if let errorMessage { Text(errorMessage).font(.caption).foregroundStyle(.orange) }
            TextField("搜索音色、名称或特征", text: $query).textFieldStyle(.roundedBorder).focused($searchField, equals: .voice)
            Picker("音色筛选", selection: $tab) {
                ForEach(VoiceFilter.allCases, id: \.self) { Text($0.title).tag($0) }
            }.pickerStyle(.menu)
            Text("当前音色").font(.caption).foregroundStyle(.secondary)
            if let current = LineupCatalog.currentEntry(of: effectiveProfile, entries: catalogEntries) {
                voiceRow(current)
            } else {
                Text(LineupCatalog.voice(of: effectiveProfile).name).accessibilityValue("当前音色")
            }
            if tab == .presets {
                DepartmentPresets(department: profile.department, model: model, store: store, embedded: true)
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 8) {
                        let presentation = LineupCatalog.presentation(query: query, filter: tab, favorites: store.snapshot.favoriteVoices ?? [], configured: Set(services.configured.map(\.rawValue)), entries: catalogEntries)
                        if presentation.available.isEmpty && presentation.locked.isEmpty { PearlEmptyState(title: "没有匹配音色", symbol: "magnifyingglass", detail: "试试其他名称、语言或筛选。") }
                        ForEach(presentation.available, id: \.0) { name, rows in
                            Text(name).font(.caption).foregroundStyle(.secondary)
                            ForEach(rows) { entry in voiceRow(entry) }
                        }
                        ForEach(presentation.locked, id: \.0) { provider, rows in
                            Button { connectProvider() } label: {
                                HStack { Text("连接 \(LineupCatalog.providerName(provider)) 解锁 \(rows.count) 个音色"); Spacer(); Image(systemName: "chevron.right") }
                            }.buttonStyle(.plain).padding(.vertical, 8)
                        }
                    }
                }
            }
            Text("音色绑定只影响后续任务。云端失败默认停止；可在朗读设置中允许备用声音。").font(.caption2).foregroundStyle(.secondary)
            Text(player.status).font(.caption).foregroundStyle(.secondary)
        }.padding(20)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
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
            .sheet(isPresented: $showReadingSettings) {
                if let latest = store.snapshot.agents.first(where: { $0.id == profile.id }) { VoiceEditor(profile: store.resolvedProfile(latest), model: model) }
            }
    }
    private func voiceRow(_ entry: LineupCatalog.Entry) -> some View {
        HStack(spacing: 8) {
            Button { model.perform { try store.toggleFavorite(entry.binding) } } label: {
                Image(systemName: (store.snapshot.favoriteVoices ?? []).contains(entry.id) ? "star.fill" : "star")
            }.buttonStyle(.plain).foregroundStyle((store.snapshot.favoriteVoices ?? []).contains(entry.id) ? Color.yellow : Color.secondary)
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
                VStack(alignment: .leading, spacing: 3) {
                    Text(entry.binding.name).fontWeight(.medium)
                    Text(LineupCatalog.providerName(entry.binding.provider) + (entry.selectable ? " · 免 Key" : services.available(entry.binding.provider) ? " · 已连接" : " · 需要 Key")).font(.caption2)
                }.frame(maxWidth: .infinity, alignment: .leading)
            }.buttonStyle(.plain).foregroundStyle(services.available(entry.binding.provider) ? .primary : .secondary)
                .accessibilityValue(LineupCatalog.voice(of: effectiveProfile).id == entry.id ? "当前音色" : "未选择")
            Button {
                var preview = effectiveProfile; preview.overridesDefaults = true; preview.catalogVoice = entry.binding
                preview.voice = preview.voice.binding(entry.binding)
                player.preview(preview)
            } label: { Image(systemName: "play.circle") }
                .buttonStyle(.plain).disabled(!services.available(entry.binding.provider)).help("试听").accessibilityLabel("试听 \(entry.binding.name)")
            if LineupCatalog.voice(of: effectiveProfile).id == entry.id { Image(systemName: "checkmark").foregroundStyle(.tint).accessibilityLabel("当前音色").accessibilityValue(entry.binding.name) }
        }.padding(12).pearlCard(highlighted: LineupCatalog.voice(of: effectiveProfile).id == entry.id)
    }
}
