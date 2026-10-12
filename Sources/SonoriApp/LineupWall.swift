import SwiftUI
import AVFoundation
import SonoriCore

private enum LineupSelection: Hashable {
    case all, platform(String), group(String)
}

struct LineupWall: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    @ObservedObject private var preferences = ShellPreferences.shared
    @Environment(\.openSettings) private var openSettings
    @State private var selection: LineupSelection? = .all
    @State private var selected: AgentIdentity?
    @State private var query = ""
    @FocusState private var searchField: LineupSearchField?
    @State private var groupName = ""
    @State private var addingGroup = false
    @State private var presetDepartment: String?
    @State private var showEnded = false

    private var platforms: [PlatformInfo] {
        let sources = Set(store.snapshot.agents.map { $0.id.source } + store.snapshot.connections.map(\.kind))
        return PlatformInfo.all.filter { sources.contains($0.source) }
    }
    private var members: [AgentProfile] {
        store.snapshot.agents.filter { profile in
            let matches: Bool
            switch selection {
            case .platform(let source): matches = profile.id.source == source
            case .group(let name): matches = profile.department == name
            default: matches = true
            }
            // S6 supplies the filter surface. S7 owns lifecycle classification.
            return matches && !showEnded && (query.isEmpty || "\(model.displayName(profile)) \(model.sourceLabel(profile.id.source)) \(LineupCatalog.voice(of: store.resolvedProfile(profile)).name)".localizedCaseInsensitiveContains(query))
        }.sorted {
            let lhs = preferences.isPinned($0.id), rhs = preferences.isPinned($1.id)
            return lhs != rhs ? lhs : model.displayName($0).localizedStandardCompare(model.displayName($1)) == .orderedAscending
        }
    }
    var body: some View {
        NavigationSplitView {
            List(selection: $selection) {
                Label("全部", systemImage: "person.2").frame(minHeight: 32).tag(LineupSelection.all)
                ForEach(platforms, id: \.source) { platform in
                    HStack(spacing: 8) {
                        PlatformBadge(source: platform.source)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(platform.name)
                            platformStatus(platform).font(.body).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Text("\(store.snapshot.agents.filter { $0.id.source == platform.source }.count)").monospacedDigit()
                            .accessibilityLabel("\(store.snapshot.agents.filter { $0.id.source == platform.source }.count) 位说话者")
                        Button {
                            preferences.panel = .sources; preferences.sourceDetail = platform.source
                            ShellWindowOpener.settings(using: openSettings)
                        } label: { Image(systemName: "info.circle").lineupIconTarget() }
                            .buttonStyle(.borderless).accessibilityLabel("\(platform.name) 来源设置")
                    }.frame(minHeight: 32).tag(LineupSelection.platform(platform.source))
                }
                if !store.lineupGroups.isEmpty {
                    Section("我的分组") {
                        ForEach(store.lineupGroups, id: \.self) { name in
                            Label(name, systemImage: "folder").frame(minHeight: 32).tag(LineupSelection.group(name))
                                .contextMenu { Button("套用预设包…") { presetDepartment = name } }
                                .dropDestination(for: String.self) { tokens, _ in
                                    let ids = tokens.compactMap(AgentIdentity.fromDragToken)
                                    guard !ids.isEmpty, ids.count == tokens.count else { return false }
                                    do { try store.moveAgents(ids, to: name); return true }
                                    catch { model.notice = error.localizedDescription; return false }
                                }
                        }
                    }
                }
            }.listStyle(.sidebar).environment(\.defaultMinListRowHeight, 32)
                .navigationSplitViewColumnWidth(min: 200, ideal: 230, max: 300)
        } detail: {
            VStack(spacing: 4) {
                TextField("搜索说话者或音色", text: $query).textFieldStyle(.roundedBorder)
                    .focused($searchField, equals: .lineup).padding(12)
                List(selection: $selected) {
                    ForEach(LineupSessionGroup.groups(members), id: \.id) { group in
                        if let title = group.title {
                            DisclosureGroup {
                                ForEach(group.members) { profile in row(profile) }
                            } label: {
                                Label("\(title) · \(group.members.count) 个会话", systemImage: "folder").frame(minHeight: 32)
                            }
                        } else {
                            ForEach(group.members) { profile in row(profile) }
                        }
                    }
                }.listStyle(.inset).environment(\.defaultMinListRowHeight, 32)
                    .overlay {
                        if members.isEmpty {
                            ContentUnavailableView(showEnded ? "暂无已结束会话" : "没有匹配的说话者", systemImage: "person.2",
                                description: Text(showEnded ? "会话自动归档将在后续版本提供。" : "在设置 › 来源接入平台，或调整筛选。"))
                        }
                    }
                Divider()
                HStack(spacing: 8) {
                    Picker("会话状态", selection: $showEnded) {
                        Text("活跃").tag(false); Text("已结束").tag(true)
                    }.pickerStyle(.segmented).frame(width: 160)
                    Spacer()
                    Text(player.status).font(.body).foregroundStyle(.secondary).lineLimit(1)
                    Button("停止试听") { if player.current == nil { player.skip() } }.disabled(player.current != nil)
                }.padding(12)
                if !model.notice.isEmpty { Text(model.notice).font(.body).foregroundStyle(.secondary).padding(.horizontal, 12) }
            }.frame(minWidth: 360)
        }
        .font(.body).controlSize(.regular)
        .inspector(isPresented: Binding(get: { selected != nil }, set: { if !$0 { selected = nil } })) {
            if let identity = selected, let profile = store.snapshot.agents.first(where: { $0.id == identity }) {
                LineupVoiceDrawer(profile: profile, model: model, store: store, player: player, services: model.voiceServices, searchField: $searchField, close: { selected = nil })
                    .id(identity).inspectorColumnWidth(min: 320, ideal: 380, max: 440)
            }
        }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    Button("新建分组…") { addingGroup = true }
                    if case .group(let name) = selection { Button("套用预设包…") { presetDepartment = name } }
                } label: { Image(systemName: "ellipsis.circle").lineupIconTarget() }.accessibilityLabel("阵容操作").accessibilityIdentifier("lineup-actions")
            }
        }
        .alert("新建分组", isPresented: $addingGroup) {
            TextField("分组名称", text: $groupName)
            Button("取消", role: .cancel) { groupName = "" }
            Button("创建") {
                model.perform { try store.createDepartment(groupName); selection = .group(groupName.trimmingCharacters(in: .whitespacesAndNewlines)); groupName = "" }
            }.disabled(groupName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        } message: { Text("分组只用于筛选；添加成员不会改变声音。") }
        .sheet(isPresented: Binding(get: { presetDepartment != nil }, set: { if !$0 { presetDepartment = nil } })) {
            if let department = presetDepartment { DepartmentPresets(department: department, model: model, store: store) }
        }
        .focusedSceneValue(\.lineupActions, LineupActions(search: { searchField = selected == nil ? .lineup : .voice }))
        .onChange(of: selection) { _, _ in selected = nil }
        .onChange(of: showEnded) { _, _ in selected = nil }
        .task { seedPreview() }
    }
    @ViewBuilder private func platformStatus(_ platform: PlatformInfo) -> some View {
        let states = store.snapshot.connections.filter { $0.kind == platform.source }.map { model.connectionState($0) }
        if !model.sourceEnabled(platform.source) { Label("已停用", systemImage: "pause.circle") }
        else if states.contains(where: { if case .failed = $0 { return true }; return false }) { Label("出错", systemImage: "exclamationmark.triangle") }
        else if states.contains(where: \.isConnected) { Label("已连接", systemImage: "checkmark.circle") }
        else { Label("未连接", systemImage: "minus.circle") }
    }
    private func row(_ profile: AgentProfile) -> some View {
        let effective = store.resolvedProfile(profile)
        let rule = effective.milestoneRule.effectiveAnnouncement
        return HStack(spacing: 8) {
            PlatformBadge(source: profile.id.source)
            VStack(alignment: .leading, spacing: 4) {
                Text(model.displayName(profile)).lineLimit(1)
                Text(profile.hasOverrides ? LineupCatalog.voice(of: effective).name : "跟随默认").font(.body).foregroundStyle(.secondary)
            }
            if preferences.isPinned(profile.id) { Image(systemName: "pin.fill").accessibilityLabel("已钉住") }
            Spacer(minLength: 4)
            Image(systemName: rule == .chimeOnly ? "bell" : rule == .milestones ? "star" : "text.bubble")
                .help(rule.label).accessibilityLabel(rule.label)
            if let date = store.snapshot.reports.filter({ $0.agent == profile.id }).map(\.occurredAt).max() {
                Text(date, style: .relative).font(.subheadline).foregroundStyle(.secondary).help("最近回报时间")
            } else { Text("暂无回报").font(.body).foregroundStyle(.secondary) }
            Button { player.preview(profile) } label: { Image(systemName: "play.fill").lineupIconTarget() }
                .buttonStyle(.borderless).accessibilityLabel("试听 \(model.displayName(profile))")
        }.lineupRowSurface().padding(.bottom, 4)
            .listRowInsets(EdgeInsets(top: 0, leading: 8, bottom: 0, trailing: 8))
            .listRowSeparator(.hidden).tag(profile.id).help(LineupCatalog.identityTooltip(profile.id))
            .draggable(profile.id.dragToken)
            .contextMenu {
                Button("检查说话者") { selected = profile.id }
                Menu("添加到分组") {
                    ForEach(store.lineupGroups, id: \.self) { name in
                        Button(name) { model.perform { try store.moveAgent(profile.id, to: name) } }
                    }
                    if store.lineupGroups.isEmpty { Text("请先新建分组") }
                }
                if store.lineupGroups.contains(profile.department) {
                    Button("移出分组") { model.perform { try store.moveAgent(profile.id, to: "未分组") } }
                }
                Button(preferences.isPinned(profile.id) ? "取消钉住" : "钉住") { preferences.setPinned(!preferences.isPinned(profile.id), for: profile.id) }
            }
    }
    private func seedPreview() {
        guard ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), ProcessInfo.processInfo.arguments.contains("--lineup-preview"), store.snapshot.agents.isEmpty else { return }
        model.perform {
            for (index, platform) in PlatformInfo.all.enumerated() {
                for session in 0..<(platform.source == "cursor" ? 3 : 1) {
                    let scope = platform.source == "cursor" ? "local:fixture:cursor:sonori" : "fixture-account-\(index)"
                    var profile = AgentProfile(id: .init(source: platform.source, accountScope: scope, stableAgentID: "fixture-speaker-\(index)-\(session)"), name: platform.isShortLived ? "修复界面 \(session + 1)" : "测试助手", voice: store.defaultVoice)
                    profile.overridesDefaults = false
                    try store.save(profile)
                    try store.receive(Report(nativeID: "fixture-history", agent: profile.id, text: "隔离示例回报。", occurredAt: .now), historical: true)
                }
            }
            selected = store.snapshot.agents.first?.id
        }
    }
}

/// Only known workspace metadata is folded; missing projects remain individual rows.
struct LineupSessionGroup: Identifiable {
    let id: String
    let title: String?
    var members: [AgentProfile]
    @MainActor static func groups(_ profiles: [AgentProfile]) -> [Self] {
        var result: [Self] = []
        for profile in profiles {
            let workspace = PlatformInfo.info(for: profile.id.source).isShortLived ? LineupCatalog.workspace(of: profile.id) : nil
            let key = workspace == nil ? profile.id.dragToken : AgentIdentity(source: profile.id.source, accountScope: profile.id.accountScope, stableAgentID: "").dragToken
            if let index = result.firstIndex(where: { $0.id == key }) { result[index].members.append(profile) }
            else { result.append(Self(id: key, title: workspace, members: [profile])) }
        }
        return result
    }
}

struct DepartmentPresets: View {
    let department: String
    let model: AppModel
    @ObservedObject var store: InboxStore
    @Environment(\.dismiss) private var dismiss
    var embedded = false
    @State private var presets = LineupCatalog.presets
    @State private var conflicts: [AgentIdentity] = []
    @State private var editingReading: AgentProfile?
    @State private var errorMessage: String?
    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("\(department) · 预设包").font(.title3)
            Text("仅在套用时为组内成员设置独立音色；移动分组不会改声音。").font(.body).foregroundStyle(.secondary)
            ForEach(presets, id: \.0) { name, voices in
                HStack(spacing: 8) {
                    VStack(alignment: .leading, spacing: 4) { Text(name); Text("\(voices.count) 个音色").font(.body).foregroundStyle(.secondary) }
                    Spacer()
                    Button("套用") {
                        do {
                            guard let current = LineupCatalog.presets.first(where: { $0.0 == name }) else { throw LineupFailure.unavailableVoice }
                            try LineupCatalog.ensureAvailable(current.1)
                            try store.applyPreset(current.1, to: department)
                            conflicts = []; errorMessage = nil
                            model.notice = "已为 \(department) 分配不重复音色。"
                            if !embedded { dismiss() }
                        } catch {
                            if case LineupFailure.languageConflict(let identities) = error { conflicts = identities }
                            else { conflicts = [] }
                            errorMessage = error.localizedDescription
                        }
                    }
                }
            }
            if let errorMessage { Text(errorMessage).foregroundStyle(.red) }
            ForEach(conflicts, id: \.self) { identity in
                if let profile = store.snapshot.agents.first(where: { $0.id == identity }) {
                    Button("调整 \(model.displayName(profile)) 的朗读设置…") { editingReading = profile }
                        .help("\(identity.source) · \(identity.accountScope) · \(identity.stableAgentID)")
                }
            }
            if !embedded { Button("关闭") { dismiss() } }
        }.padding(embedded ? 0 : 20).frame(width: embedded ? nil : 520).font(.body).controlSize(.regular)
            .onAppear { presets = LineupCatalog.presets }
            .onReceive(NotificationCenter.default.publisher(for: AVSpeechSynthesizer.availableVoicesDidChangeNotification).receive(on: RunLoop.main)) { _ in presets = LineupCatalog.presets }
            .sheet(item: $editingReading) { VoiceEditor(profile: store.resolvedProfile($0), model: model) }
    }
}
