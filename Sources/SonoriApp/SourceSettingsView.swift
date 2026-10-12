import SwiftUI
import SonoriCore

struct SourceSettingsView: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @State private var selection: Set<AgentIdentity> = []
    @State private var advanced = false
    @State private var connecting = false
    private var unconnected: [SourceCandidate] {
        model.candidates.filter { candidate in !store.snapshot.connections.contains { $0.identity == candidate.identity } }
    }
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                PearlHeading(title: "来源", subtitle: "只接收你确认过的会话；首次与离线补收静默进入历史。")
                Text("来源范围").font(.caption).foregroundStyle(.secondary)
                HStack {
                    ForEach(SourceKind.allCases) { kind in
                        Toggle(kind.title, isOn: Binding(get: { model.sourceEnabled(kind.rawValue) }, set: { model.setSourceEnabled(kind, $0) }))
                            .accessibilityIdentifier("source-toggle-\(kind.rawValue)")
                    }
                }
                VStack(alignment: .leading, spacing: 10) {
                    Toggle("自动发现", isOn: Binding(get: { model.sourcePreferences.automaticDiscovery }, set: {
                        model.setAutomaticDiscovery($0)
                        Task { await model.refreshCandidates() }
                    })).accessibilityIdentifier("source-auto-discovery")
                    Text("关闭某来源会停止该来源的发现和读取；关闭自动发现只停止列出新候选，已确认连接仍继续接收。").font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }.frame(maxWidth: .infinity, alignment: .leading).padding(16).background(.tint.opacity(0.08), in: RoundedRectangle(cornerRadius: 12))
                Text("已确认连接").font(.caption).foregroundStyle(.secondary)
                if store.snapshot.connections.isEmpty { PearlEmptyState(title: "尚无连接", symbol: "link", detail: "选择候选会话并确认后，在这里管理连接。") }
                VStack(spacing: 0) {
                    ForEach(store.snapshot.connections) { connection in
                        HStack(spacing: 12) {
                            Image(systemName: "link").foregroundStyle(.tint)
                                .frame(width: 32, height: 32).background(.tint.opacity(0.08), in: RoundedRectangle(cornerRadius: 8))
                            VStack(alignment: .leading) {
                                Text("\(model.sourceLabel(connection.kind)) · \(connection.sessionID)").lineLimit(1)
                                Text(model.connectionState(connection).label).font(.caption).foregroundStyle(.secondary)
                            }.accessibilityElement(children: .combine)
                            Spacer()
                            Button("断开") { model.disconnect(connection) }
                                .accessibilityLabel("断开 \(connection.sessionID)")
                        }.padding(16)
                        if connection.id != store.snapshot.connections.last?.id { Divider().padding(.horizontal, 16) }
                    }
                }.pearlCard()
                HStack {
                    Text("候选会话（最新在前）").font(.caption).foregroundStyle(.secondary)
                    Spacer()
                    Button(model.discovering ? "正在发现…" : "刷新候选") { Task { await model.refreshCandidates() } }
                        .disabled(!model.sourcePreferences.automaticDiscovery || model.discovering)
                }
                ForEach(model.discoveryNotices, id: \.self) { Text($0).font(.caption).foregroundStyle(.secondary) }
                if unconnected.isEmpty { Text(model.sourcePreferences.automaticDiscovery ? "暂无新候选；也可在高级中手动选择。" : "开启自动发现以查找本机来源。").font(.caption) }
                ForEach(unconnected) { candidate in
                    Toggle(isOn: Binding(get: { selection.contains(candidate.id) }, set: { if $0 { selection.insert(candidate.id) } else { selection.remove(candidate.id) } })) {
                        VStack(alignment: .leading) {
                            Text(candidate.name).lineLimit(1)
                            Text(candidate.url.path).font(.caption2).foregroundStyle(.secondary).lineLimit(1).help(candidate.url.path)
                        }
                    }.padding(12).pearlCard().disabled(connecting).accessibilityIdentifier("source-candidate")
                }
                Button(connecting ? "正在接入…" : "确认接收所选会话") {
                    let chosen = selection
                    connecting = true
                    Task { await model.confirmCandidates(chosen); selection = []; connecting = false }
                }.disabled(connecting || !unconnected.contains { selection.contains($0.id) })
                    .accessibilityIdentifier("source-confirm")
                DisclosureGroup("高级：手动选择文件", isExpanded: $advanced) {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(SourceKind.allCases) { kind in
                            Button("选择 \(kind.title) 会话…") { model.connect(source: kind.rawValue) }.disabled(!model.sourceEnabled(kind.rawValue))
                        }
                        Button("选择 Yobiru 已认证回报…") { model.connect(source: "yobiru") }
                        if let scope = model.sourcePreferences.grokScope {
                            Text("Grok 固定账号范围：\(scope.suffix(12))").font(.caption)
                            Button("重置 Grok 账号范围") { model.resetGrokScope() }
                                .disabled(store.snapshot.connections.contains { $0.kind == "grok-bot-cache" })
                        }
                        Text("Cursor 只读 agent-transcripts；不读 chats 或 IDE 数据库，不改 hooks。Grok 仅接收固定账号的直接 bot 缓存。").font(.caption).foregroundStyle(.secondary)
                    }.padding(.top, 8)
                }
                Text(model.notice).font(.caption).foregroundStyle(.secondary)
            }.padding(28)
        }.accessibilityIdentifier("source-settings")
    }
}

struct GeneralPlaybackSettings: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    var body: some View {
        Toggle("自动播报总开关", isOn: Binding(get: { store.snapshot.automatic }, set: { value in model.perform { try store.update { $0.automatic = value } } }))
        Toggle("勿扰时段", isOn: Binding(get: { store.snapshot.quietHoursEnabled }, set: { value in model.perform { try store.update { $0.quietHoursEnabled = value } } }))
        HStack {
            Picker("从", selection: Binding(get: { store.snapshot.quietStart }, set: { value in model.perform { try store.update { $0.quietStart = value } } })) { ForEach(0..<24) { Text("\($0):00").tag($0) } }
            Picker("到", selection: Binding(get: { store.snapshot.quietEnd }, set: { value in model.perform { try store.update { $0.quietEnd = value } } })) { ForEach(0..<24) { Text("\($0):00").tag($0) } }
        }
    }
}
