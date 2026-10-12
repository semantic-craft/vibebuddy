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
    let close: () -> Void
    @State private var catalogEntries = LineupCatalog.entries
    @State private var errorMessage: String?
    @State private var showReadingSettings = false
    @State private var query = ""
    @State private var tab = "全部"
    @Environment(\.openWindow) private var openWindow
    private let tabs = ["全部", "中文", "日语", "韩语", "英语", "★ 收藏", "预设包"]
    var language: String { ["中文": "zh", "日语": "ja", "韩语": "ko", "英语": "en"][tab] ?? tab }
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack { Text("\(profile.name) · 声音").font(.headline); Spacer(); Button("完成", action: close) }
            HStack {
                Text("朗读语言：\((profile.reading ?? ReadingSettings()).language.label)").font(.caption)
                Spacer()
                Button("调整朗读设置…") { showReadingSettings = true }.font(.caption)
            }
            if let errorMessage { Text(errorMessage).font(.caption).foregroundStyle(.orange) }
            TextField("搜索音色、名称或特征", text: $query).textFieldStyle(.roundedBorder)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 70))]) {
                ForEach(tabs, id: \.self) { value in Button(value) { tab = value }.tint(tab == value ? .accentColor : .secondary) }
            }
            if tab == "预设包" {
                DepartmentPresets(department: profile.department, model: model, store: store, embedded: true)
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 8) {
                        let groups = LineupCatalog.groups(query: query, language: language, favorites: store.snapshot.favoriteVoices ?? [], entries: catalogEntries)
                        if groups.isEmpty { Text("没有匹配音色").foregroundStyle(.secondary) }
                        ForEach(groups, id: \.0) { name, rows in
                            Text(name).font(.caption).foregroundStyle(.secondary)
                            ForEach(rows) { entry in voiceRow(entry) }
                        }
                    }
                }
            }
            Text("音色绑定只影响后续任务。云端失败默认停止；可在朗读设置中允许备用声音。").font(.caption2).foregroundStyle(.secondary)
            Text(player.status).font(.caption).foregroundStyle(.secondary)
        }.padding(16)
             .onAppear { catalogEntries = LineupCatalog.entries; services.refresh() }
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
                if let latest = store.snapshot.agents.first(where: { $0.id == profile.id }) { VoiceEditor(profile: latest, model: model) }
            }
    }
    private func voiceRow(_ entry: LineupCatalog.Entry) -> some View {
        HStack(spacing: 8) {
            Button { model.perform { try store.toggleFavorite(entry.binding) } } label: {
                Image(systemName: (store.snapshot.favoriteVoices ?? []).contains(entry.id) ? "star.fill" : "star")
            }.buttonStyle(.plain).foregroundStyle(.yellow)
            Button {
                if services.available(entry.binding.provider) {
                    do {
                        try LineupCatalog.ensureAvailable([entry.binding])
                        try store.assignVoice(entry.binding, to: profile.id)
                        errorMessage = nil
                    } catch { errorMessage = error.localizedDescription }
                }
                else { model.showVoiceProviders = true; ShellWindowOpener.open(id: "preferences", using: openWindow) }
            } label: {
                VStack(alignment: .leading, spacing: 3) {
                    Text(entry.binding.name).fontWeight(.medium)
                    Text(entry.providerLabel).font(.caption2)
                }.frame(maxWidth: .infinity, alignment: .leading)
            }.buttonStyle(.plain).foregroundStyle(services.available(entry.binding.provider) ? .primary : .secondary)
            Button {
                var preview = profile; preview.catalogVoice = entry.binding
                preview.voice = preview.voice.binding(entry.binding)
                player.preview(preview)
            } label: { Image(systemName: "play.circle") }
                .buttonStyle(.plain).disabled(!services.available(entry.binding.provider)).help("试听")
            if LineupCatalog.voice(of: profile).id == entry.id { Image(systemName: "checkmark").foregroundStyle(.tint) }
        }.padding(8).background(.quaternary.opacity(0.3), in: RoundedRectangle(cornerRadius: 8))
    }
}
