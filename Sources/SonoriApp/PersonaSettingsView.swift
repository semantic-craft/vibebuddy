import SwiftUI
import SonoriCore
import SonoriAudio

/// 设置 › 人设: pick the global persona, see what each one binds, and manage the files.
struct PersonaSettingsView: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject private var library = PersonaLibrary.shared
    var body: some View {
        Form {
            Section {
                Picker("全局人设", selection: Binding(get: { store.snapshot.persona ?? "" }, set: { value in
                    model.perform { try store.setPersona(value.isEmpty ? nil : value) }
                })) {
                    Text("标准（不改语气）").tag("")
                    ForEach(library.catalog.personas) { Text($0.name).tag($0.id) }
                }.accessibilityIdentifier(AXID.persona("global"))
            } header: { Text("当前人设") } footer: {
                Text("所有没有单独设人设的说话者都按它播报；阵容侧栏里可以给某个说话者单独选。人设只改语气、声线和配套音色，不增删事实。")
            }
            Section("人设列表") {
                ForEach(library.catalog.personas) { persona in
                    VStack(alignment: .leading, spacing: Theme.Space.xs) {
                        HStack {
                            Text(persona.name).fontWeight(.medium)
                            if store.snapshot.persona == persona.id { Text("当前").font(Theme.Font.meta).foregroundStyle(.secondary) }
                            Spacer()
                            Text(persona.id).font(Theme.Font.meta.monospaced()).foregroundStyle(.tertiary)
                        }
                        if !persona.description.isEmpty { Text(persona.description).font(Theme.Font.body).foregroundStyle(.secondary) }
                        Text(Self.bindingSummary(persona)).font(Theme.Font.meta).foregroundStyle(.secondary)
                        if let line = persona.previewLine(.chinese) ?? persona.previewLine(.japanese) ?? persona.previewLine(.english) {
                            Text("“\(line)”").font(Theme.Font.meta).foregroundStyle(.secondary).lineLimit(2)
                        }
                    }.padding(.vertical, Theme.Space.xs)
                        .accessibilityElement(children: .combine)
                        .accessibilityIdentifier(AXID.persona("row." + persona.id))
                }
                ForEach(library.failures.sorted(by: { $0.key < $1.key }), id: \.key) { failure in
                    Label("\(failure.key).md 未载入：\(failure.value)", systemImage: "exclamationmark.triangle").foregroundStyle(.orange)
                        .accessibilityIdentifier(AXID.persona("failure." + failure.key))
                }
            }
            Section {
                HStack {
                    Button("重新载入人设文件") { library.reload() }.accessibilityIdentifier(AXID.persona("reload"))
                    if let directory = library.directory {
                        Button("在 Finder 中显示") { NSWorkspace.shared.activateFileViewerSelecting([directory]) }.accessibilityIdentifier(AXID.persona("reveal"))
                    }
                }
            } header: { Text("人设文件") } footer: {
                Text(library.directory.map { "每个人设是 \($0.path) 里的一个 Markdown 文件：开头的元数据写名字、语速（speed）、音高（pitch）和各服务商的配套音色（voices），正文的「## 声线」是给语音服务商的发音指令，「## 口吻」是改写摘要的语气要求，「## 示例」是试听用的句子。复制一个现有文件改名即可新增；改完点「重新载入」。" } ?? "隔离实例只用内置人设。")
            }
        }.formStyle(.grouped).accessibilityIdentifier(AXID.persona("settings"))
    }
    static func bindingSummary(_ persona: Persona) -> String {
        let voices = persona.voices.keys.map(\.display).sorted()
        let voiceText = voices.isEmpty ? "不换音色" : "配套音色：" + voices.joined(separator: "、")
        let languages = Set(persona.tones.keys).union(persona.wordings.keys).map(\.rawValue).sorted().joined(separator: " ")
        return voiceText + " · 语言：" + (languages.isEmpty ? "无" : languages)
    }
}
