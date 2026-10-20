import SwiftUI
import SonoriCore
import SonoriAudio

/// 设置 › 人设: one card per persona file (name, description, sample, bound voices, preview,
/// use as global, edit); files that fail to parse are listed below, never silently dropped.
struct PersonaSettingsView: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject private var library = PersonaLibrary.shared
    @State private var notice = ""
    private var globalName: String { library.catalog[store.snapshot.persona]?.name ?? "标准" }
    private static let columns = [GridItem(.flexible(), spacing: Theme.Space.md), GridItem(.flexible(), spacing: Theme.Space.md)]
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Space.lg) {
                HStack(alignment: .firstTextBaseline, spacing: Theme.Space.md) {
                    Text("全局用「\(globalName)」。点「用作全局」应用到跟随全局的项目；项目自定义人设不受影响。试听使用默认系统声音和预写示例句，实际播报效果取决于项目的音色、语言及朗读方式。")
                        .font(Theme.Font.body).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier(AXID.persona("global"))
                    Spacer(minLength: Theme.Space.sm)
                    if let directory = library.directory {
                        Button("在 Finder 中显示") { NSWorkspace.shared.activateFileViewerSelecting([directory]) }.accessibilityIdentifier(AXID.persona("reveal"))
                        Button("新建人设…") { createPersona() }.accessibilityIdentifier(AXID.persona("create"))
                    }
                }
                HStack(spacing: Theme.Space.sm) {
                    Text("不用人设时").font(Theme.Font.meta).foregroundStyle(.secondary)
                    Chip(title: store.snapshot.persona == nil ? "标准（当前全局）" : "标准（不改语气）", selected: store.snapshot.persona == nil, identifier: AXID.persona("row.none")) { model.perform { try store.setPersona(nil) } }
                        .accessibilityHint("用说话者自己的音色直接念，不改语气")
                }
                LazyVGrid(columns: Self.columns, spacing: Theme.Space.md) {
                    ForEach(library.catalog.personas) { persona in card(persona) }
                }
                if !library.failures.isEmpty {
                    VStack(alignment: .leading, spacing: Theme.Space.xs) {
                        ForEach(library.failures.sorted(by: { $0.key < $1.key }), id: \.key) { failure in
                            Label("\(failure.key).md 解析失败：\(failure.value)。其余人设正常。", systemImage: "exclamationmark.triangle").foregroundStyle(.orange)
                                .accessibilityIdentifier(AXID.persona("failure." + failure.key))
                        }
                        Button("重新载入") { library.reload() }.accessibilityIdentifier(AXID.persona("reload"))
                    }.padding(Theme.Space.md).frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.orange.opacity(Theme.Opacity.hover), in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
                }
                if !notice.isEmpty { Text(notice).font(Theme.Font.meta).foregroundStyle(.secondary).accessibilityIdentifier(AXID.persona("notice")) }
                Text(library.directory.map { "每个人设是 \($0.path) 里的一个 Markdown 文件：元数据写名字、语速、音高和各服务商的配套音色，正文「## 声线」是发音指令，「## 口吻」是摘要语气，「## 示例」是试听句，「## 开场」是接到任务时的那句。改完文件点「重新载入」。" } ?? "隔离实例只用内置人设。")
                    .font(Theme.Font.meta).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                Button("重新载入人设文件") { library.reload() }.accessibilityIdentifier(AXID.persona("reloadAll"))
            }.padding(Theme.Space.xl)
        }.accessibilityIdentifier(AXID.persona("settings"))
    }
    private func card(_ persona: Persona) -> some View {
        let isGlobal = store.snapshot.persona == persona.id
        let previewing = player.isPreviewing && previewingID == persona.id
        return VStack(alignment: .leading, spacing: Theme.Space.sm) {
            HStack(spacing: Theme.Space.sm) {
                Text(String(persona.name.prefix(1))).font(Theme.Font.rowTitle).foregroundStyle(.white)
                    .frame(width: Theme.Size.tile, height: Theme.Size.tile)
                    .background(Self.tint(persona.id), in: RoundedRectangle(cornerRadius: Theme.Size.tile * Theme.Radius.tileRatio, style: .continuous))
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                    Text(persona.name).font(Theme.Font.rowTitle).lineLimit(1)
                    Text(persona.description.isEmpty ? persona.id : persona.description).font(Theme.Font.meta).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: Theme.Space.xs)
                if isGlobal {
                    Text("全局").font(Theme.Font.meta).fontWeight(.semibold).foregroundStyle(Color.accentColor)
                        .padding(.horizontal, Theme.Space.sm).padding(.vertical, Theme.Space.xxs)
                        .background(Color.accentColor.opacity(Theme.Opacity.selected), in: Capsule())
                        .accessibilityLabel("当前全局人设")
                }
            }
            Text("“\((persona.previewLine(.chinese) ?? persona.previewLine(.japanese) ?? persona.previewLine(.english)) ?? "（没有示例句）")”")
                .font(Theme.Font.body).lineLimit(3).frame(maxWidth: .infinity, alignment: .leading)
                .padding(Theme.Space.sm).background(Theme.Surface.canvas, in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
            Text(Self.bindingSummary(persona)).font(Theme.Font.meta).foregroundStyle(.secondary).lineLimit(2)
            Text("示例试听 · " + PersonaFeedback.describe(profile: PersonaFeedback.previewProfile(persona, store: store), store: store, catalog: library.catalog))
                .font(Theme.Font.meta).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: Theme.Space.sm) {
                Button(previewing ? "停止" : "试听") { preview(persona) }
                    .accessibilityLabel(previewing ? "停止试听 \(persona.name)" : "试听 \(persona.name)").accessibilityIdentifier(AXID.persona("preview." + persona.id))
                Button(isGlobal ? "当前全局" : "用作全局") { model.perform { try store.setPersona(persona.id) } }.disabled(isGlobal)
                    .accessibilityLabel(isGlobal ? "\(persona.name) 已是全局人设" : "把 \(persona.name) 用作全局人设").accessibilityIdentifier(AXID.persona("use." + persona.id))
                Spacer()
                if let file = library.file(for: persona.id) {
                    IconButton(title: "编辑 \(persona.name) 的文件", symbol: "square.and.pencil", identifier: AXID.persona("edit." + persona.id)) { NSWorkspace.shared.open(file) }
                }
            }
        }
        .padding(Theme.Space.md)
        .background(Theme.Surface.card, in: RoundedRectangle(cornerRadius: Theme.Radius.xl, style: .continuous))
        .overlay {
            RoundedRectangle(cornerRadius: Theme.Radius.xl, style: .continuous)
                .strokeBorder(isGlobal ? Color.accentColor : Color.primary.opacity(Theme.Opacity.border), lineWidth: isGlobal ? Theme.Size.highlightedStroke : Theme.Size.stroke)
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier(AXID.persona("row." + persona.id))
        .accessibilityLabel(persona.name).accessibilityValue(isGlobal ? "当前全局" : "")
    }
    private var player: PlaybackController { model.player }
    @State private var previewingID: String?
    /// Hears the persona on the global default voice (a speaker's own voice may bind another vendor).
    private func preview(_ persona: Persona) {
        if player.isPreviewing { player.skip(); previewingID = nil; return }
        let profile = PersonaFeedback.previewProfile(persona, store: store)
        previewingID = persona.id
        if !player.preview(profile) { notice = player.status; previewingID = nil }
    }
    private func createPersona() {
        do {
            let url = try library.createPersona()
            NSWorkspace.shared.activateFileViewerSelecting([url])
            notice = "已新建 \(url.lastPathComponent)，从「严肃播报」复制；改好名字和口吻后点「重新载入」。"
        } catch { notice = "新建失败：\(error)" }
    }
    static func tint(_ id: String) -> Color {
        switch id {
        case "serious": .brand(0x3A3A3C); case "coquettish": .brand(0xE0809A); case "sultry": .brand(0x8E5EA2)
        case "sajiao": .brand(0xF28C28); case "huola": .brand(0xC8102E); default: .brand(0x6E6E73)
        }
    }
    static func bindingSummary(_ persona: Persona) -> String {
        let voices = persona.voices.keys.map { LineupCatalog.providerName($0.rawValue) }.sorted()
        let voiceText = voices.isEmpty ? "不推荐音色" : "推荐音色：" + voices.joined(separator: "、")
        let languages = Set(persona.tones.keys).union(persona.wordings.keys).map(\.rawValue).sorted().joined(separator: " ")
        return voiceText + " · 语言：" + (languages.isEmpty ? "无" : languages)
    }
}
