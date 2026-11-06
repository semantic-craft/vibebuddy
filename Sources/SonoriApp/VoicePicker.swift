import SwiftUI
import SonoriCore
import SonoriAudio

/// Language first, then the provider tiles that speak it, then that provider's voices.
/// Shared by the lineup drawer and the platform defaults.
struct VoicePicker: View {
    let entries: [LineupCatalog.Entry]
    let current: LineupVoice?
    let configured: Set<String>
    let identifier: String
    var query = ""
    /// nil hides the favorites tile and the star action.
    var favorites: [String]?
    let select: (LineupCatalog.Entry) -> Void
    let connect: (String) -> Void
    var preview: ((LineupCatalog.Entry) -> Void)?
    var toggleFavorite: ((LineupCatalog.Entry) -> Void)?
    var resetQuery: (() -> Void)?
    @State private var pickedLanguage: VoiceLanguage?
    @State private var pickedProvider: String?

    static let favoritesTile = "favorites"
    private static let languages: [VoiceLanguage] = [.chinese, .english, .japanese, .korean]
    private var language: VoiceLanguage {
        pickedLanguage ?? current.flatMap { VoiceLanguage(rawValue: String($0.language.prefix(2))) } ?? .chinese
    }
    private var tiles: [LineupCatalog.ProviderTile] {
        LineupCatalog.providerTiles(language: language, favorites: favorites, in: entries).sorted {
            tilePriority($0.provider) < tilePriority($1.provider)
        }
    }
    private func tilePriority(_ id: String) -> Int {
        if id == Self.favoritesTile { return 0 }
        if id == "system" { return 1 }
        if configured.contains(id) { return 2 }
        if id == VoiceProvider.edgeTTS.rawValue { return 3 }
        return 4
    }
    /// Keeps the browsed provider when it speaks the new language; otherwise the saved one, then the first.
    private var provider: String {
        let offered = tiles.filter { $0.count > 0 }.map(\.provider)
        return [pickedProvider, current?.provider].compactMap { $0 }.first { offered.contains($0) } ?? offered.first ?? ""
    }
    private var isSearchingAllProviders: Bool {
        !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }
    private var voices: [LineupCatalog.Entry] {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty {
            return entries
                .filter { LineupCatalog.speaks($0, language) && matchesQuery($0, query: trimmed) }
                .map { LineupCatalog.bound($0, to: language) }
        }
        return provider == Self.favoritesTile
            ? entries.filter { (favorites ?? []).contains($0.id) && LineupCatalog.speaks($0, language) }.map { LineupCatalog.bound($0, to: language) }
            : LineupCatalog.voices(of: provider, language: language, in: entries)
    }
    private func matchesQuery(_ entry: LineupCatalog.Entry, query: String) -> Bool {
        if !VoiceCatalog.search(query, in: [entry.catalog]).isEmpty { return true }
        let vendor = LineupCatalog.providerName(entry.binding.provider)
        return vendor.localizedCaseInsensitiveContains(query) || entry.binding.provider.localizedCaseInsensitiveContains(query)
    }
    private func connected(_ provider: String) -> Bool {
        provider == "system" || provider == VoiceProvider.edgeTTS.rawValue || configured.contains(provider)
    }
    private func isCurrent(_ entry: LineupCatalog.Entry) -> Bool {
        guard let current else { return false }
        return current.provider == entry.binding.provider && current.voiceID == entry.binding.voiceID && current.language.prefix(2) == entry.binding.language.prefix(2)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            Picker("朗读语言", selection: Binding(get: { language }, set: { pickedLanguage = $0 })) {
                ForEach(Self.languages, id: \.self) { Text(LineupCatalog.languageLabel($0)).tag($0) }
            }.pickerStyle(.segmented).accessibilityIdentifier(AXID.child(identifier, "voiceLanguage"))
            Text("声音服务商").font(Theme.Font.meta).foregroundStyle(.secondary)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: Theme.Size.onboardingSourceLabel), spacing: Theme.Space.xs)], spacing: Theme.Space.xs) {
                ForEach(tiles, id: \.provider) { tile in providerTile(tile) }
            }
            if !isSearchingAllProviders && provider != Self.favoritesTile && !provider.isEmpty && !connected(provider) {
                HStack {
                    Text("\(LineupCatalog.providerName(provider)) 未连接，连接后即可选用。").font(Theme.Font.body).foregroundStyle(.secondary)
                    Spacer()
                    Button("连接…") { connect(provider) }.accessibilityIdentifier(AXID.child(identifier, "connectProvider." + provider))
                }
            }
            if voices.isEmpty {
                EmptyState(title: "没有匹配音色", symbol: "magnifyingglass", detail: "换个关键词或切换朗读语言。", identifier: AXID.child(identifier, "emptyVoices")) {
                    if let resetQuery { Button("清除搜索", action: resetQuery).accessibilityIdentifier(AXID.child(identifier, "resetVoices")) }
                }
            } else {
                ScrollView {
                    LazyVGrid(columns: [GridItem(.flexible(), spacing: Theme.Space.xs), GridItem(.flexible(), spacing: Theme.Space.xs)], spacing: Theme.Space.xs) {
                        ForEach(voices) { entry in voiceCard(entry) }
                    }
                }.frame(maxHeight: Theme.Size.voiceListHeight)
            }
        }.padding(.vertical, Theme.Space.xs)
    }

    private func providerTile(_ tile: LineupCatalog.ProviderTile) -> some View {
        let selected = !isSearchingAllProviders && tile.provider == provider
        let name = tile.provider == Self.favoritesTile ? "收藏" : LineupCatalog.providerName(tile.provider)
        let detail = tile.provider == Self.favoritesTile
            ? "\(tile.count) 个"
            : configured.contains(tile.provider)
            ? "已连接 \(tile.count) 个"
            : connected(tile.provider) ? "\(tile.count) 个" : "未连接"
        return Button {
            pickedProvider = tile.provider
            if isSearchingAllProviders { resetQuery?() }
        } label: {
            HStack(spacing: Theme.Space.xs) {
                if tile.provider != Self.favoritesTile {
                    BrandTile(mark: .provider(tile.provider), size: Theme.Size.tileInline)
                }
                VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                    Text(name).font(Theme.Font.emphasis).lineLimit(1)
                    Text(detail).font(Theme.Font.meta).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: Theme.Space.none)
            }
            .frame(maxWidth: .infinity, minHeight: Theme.Size.sidebarRow - Theme.Space.md)
            .padding(.horizontal, Theme.Space.sm)
            .background(selected ? Color.accentColor.opacity(Theme.Opacity.selected) : Theme.Surface.card, in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous)
                    .strokeBorder(selected ? Color.accentColor : Color.primary.opacity(Theme.Opacity.border), lineWidth: selected ? Theme.Size.highlightedStroke : Theme.Size.stroke)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(tile.count == 0)
        .opacity(tile.count == 0 ? Theme.Opacity.disabled : Theme.Opacity.visible)
        .accessibilityLabel(name)
        .accessibilityValue([detail, selected ? "已选择" : ""].filter { !$0.isEmpty }.joined(separator: "，"))
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityIdentifier(AXID.child(identifier, "provider." + tile.provider))
    }

    private func voiceCard(_ entry: LineupCatalog.Entry) -> some View {
        let id = AXID.child(AXID.child(identifier, "voices"), entry.id)
        let current = isCurrent(entry)
        let favorite = (favorites ?? []).contains(entry.id)
        let displayTitle = isSearchingAllProviders || provider == Self.favoritesTile
            ? "\(LineupCatalog.providerName(entry.binding.provider)) \(entry.binding.name)"
            : entry.binding.name
        var actions: [SonoriRowAction] = []
        if let preview {
            actions.append(SonoriRowAction(id: AXID.child(id, "preview"), title: "试听 \(entry.binding.name)", symbol: "play.circle", enabled: connected(entry.binding.provider)) { preview(entry) })
        }
        let favoriteTitle = "\(favorite ? "取消收藏" : "收藏") \(entry.binding.name)"
        return SonoriActionRow(identifier: id, title: "选择 \(entry.binding.name)", selected: current, value: current ? "当前音色" : favorite ? "已收藏" : "", activate: {
            connected(entry.binding.provider) ? select(entry) : connect(entry.binding.provider)
        }, actions: actions) {
            Text(displayTitle).font(Theme.Font.body).lineLimit(1).truncationMode(.tail)
                .foregroundStyle(connected(entry.binding.provider) ? .primary : .secondary)
            if favorite { Image(systemName: "star.fill").font(Theme.Font.meta).foregroundStyle(.secondary).accessibilityHidden(true) }
        }
        // Favorite lives in the context menu: a second trailing button left two columns too narrow for Chinese names.
        .contextMenu { if let toggleFavorite { Button(favoriteTitle) { toggleFavorite(entry) } } }
        .accessibilityActions { if let toggleFavorite { Button(favoriteTitle) { toggleFavorite(entry) } } }
    }
}
