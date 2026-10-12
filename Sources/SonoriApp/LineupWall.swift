import SwiftUI
import AVFoundation
import SonoriCore

struct LineupWall: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    @State private var selected: AgentIdentity?
    @State private var editing: AgentProfile?
    @State private var query = ""
    @FocusState private var searchField: LineupSearchField?
    @State private var departmentName = ""
    @State private var addingDepartment = false
    @State private var presetDepartment: String?
    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            PearlHeading(title: "你的阵容", subtitle: "\(store.snapshot.agents.count) 位智能体 · 按部门管理声音")
            if let job = player.current {
                HStack {
                    Label(job.tier == .cue ? "提示音" : "正在播报", systemImage: job.tier == .cue ? "bell" : "waveform")
                    Text(job.name).fontWeight(.medium)
                    Text(job.preparedText ?? job.text).lineLimit(1).foregroundStyle(.secondary)
                    Spacer()
                    Button { player.togglePause() } label: { Image(systemName: player.isPaused ? "play.fill" : "pause.fill") }
                        .accessibilityLabel(player.isPaused ? "继续播报" : "暂停播报")
                }.padding(14).background(.tint.opacity(0.08), in: RoundedRectangle(cornerRadius: 12))
            }
            HStack {
                TextField("搜索 bot 或音色", text: $query).textFieldStyle(.roundedBorder).frame(width: 220).focused($searchField, equals: .lineup)
                Spacer()
                Text("拖动卡片调整部门").font(.caption).foregroundStyle(.secondary)
            }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 24) {
                    if store.snapshot.agents.isEmpty {
                        PearlEmptyState(title: "等待第一位智能体", symbol: "person.2", detail: "在设置 › 来源中确认会话后，为它选择一个声音。")
                    }
                    ForEach(store.departments, id: \.self) { department in departmentSection(department) }
                }.frame(maxWidth: 1120, alignment: .leading).frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
            }
            HStack { Text(player.status); Spacer(); Button("停止试听") { if player.current == nil { player.skip() } }.disabled(player.current != nil) }.font(.caption)
            Text(model.notice).font(.caption).foregroundStyle(.secondary)

        }.padding(24)
        .frame(minWidth: 360, maxWidth: .infinity, maxHeight: .infinity)
        .background(PearlAppearance.canvas)
        .inspector(isPresented: Binding(
            get: { selected != nil },
            set: { if !$0 { selected = nil } }
        )) {
            if let identity = selected, let profile = store.snapshot.agents.first(where: { $0.id == identity }) {
                LineupVoiceDrawer(profile: profile, model: model, store: store, player: player, services: model.voiceServices, searchField: $searchField, close: { selected = nil })
                    .inspectorColumnWidth(min: 320, ideal: 380, max: 440)
            }
        }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button { addingDepartment = true } label: { Image(systemName: "plus") }
                    .accessibilityLabel("添加部门").accessibilityIdentifier("lineup-add-department")
                    .popover(isPresented: $addingDepartment) {
                        VStack(alignment: .leading, spacing: 12) {
                            TextField("部门名称", text: $departmentName).onSubmit { addDepartment() }
                            Button("添加部门") { addDepartment() }.disabled(departmentName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                        }.padding().frame(width: 240)
                    }
            }
        }
        .focusedSceneValue(\.lineupActions, LineupActions(search: { searchField = selected == nil ? .lineup : .voice }))
        .task {
            guard ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), ProcessInfo.processInfo.arguments.contains("--lineup-preview"), store.snapshot.agents.isEmpty else { return }
            model.perform {
                let voices = Array(LineupCatalog.entries.filter { $0.previewable }.prefix(3))
                guard !voices.isEmpty else { return }
                for (index, platform) in PlatformInfo.all.enumerated() {
                    let entry = voices[index % voices.count]
                    var profile = AgentProfile(id: AgentIdentity(source: platform.source, accountScope: "stub-account-\(index)", stableAgentID: "stub-bot-\(index)"), name: index < 2 ? "同名 bot" : "测试助手", voice: VoiceProfile(voiceID: entry.binding.voiceID, language: entry.binding.language))
                    profile.department = index < 2 ? "开发部" : "研究部"; profile.avatar = index < 2 ? "🧪" : "🦉"
                    try store.save(profile)
                    try store.receive(Report(nativeID: "stub-history", agent: profile.id, text: "隔离示例：原文和历史收件箱保留。", occurredAt: .now), historical: true)
                }
                selected = store.snapshot.agents.first?.id
            }
        }
        .sheet(item: $editing) { AgentMetadataEditor(profile: store.resolvedProfile($0), model: model, store: store) }
        .sheet(isPresented: Binding(get: { presetDepartment != nil }, set: { if !$0 { presetDepartment = nil } })) {
            if let department = presetDepartment {
                DepartmentPresets(department: department, model: model, store: store)
            }
        }
    }
    private func addDepartment() {
        do { try store.createDepartment(departmentName); departmentName = ""; addingDepartment = false }
        catch { model.notice = error.localizedDescription }
    }
    private func members(_ department: String) -> [AgentProfile] {
        store.snapshot.agents.filter {
            $0.department == department && (query.isEmpty || "\(model.displayName($0)) \(model.sourceLabel($0.id.source)) \($0.id.stableAgentID) \(LineupCatalog.voice(of: store.resolvedProfile($0)).name)".localizedCaseInsensitiveContains(query))
        }
    }
    private func departmentSection(_ department: String) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(department).font(.headline)
                Text("\(store.snapshot.agents.filter { $0.department == department }.count) 位").foregroundStyle(.secondary)
                Spacer()
                Button("套用预设包") { presetDepartment = department }
            }
            if members(department).isEmpty {
                Text(query.isEmpty ? "暂无智能体 · 拖入卡片以分组" : "没有匹配的智能体")
                    .font(.callout).foregroundStyle(.secondary).padding(.vertical, 4)
            }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 220, maximum: 340), spacing: 14)], spacing: 14) {
                ForEach(members(department)) { profile in
                    AgentLineupCard(profile: profile, selected: selected == profile.id, model: model, player: player, connected: model.isConnected(profile), open: { selected = profile.id }, edit: { editing = profile })
                        .contentShape(Rectangle())
                        .draggable(profile.id.dragToken)
                }
            }
        }
        .padding(.vertical, 8).frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .dropDestination(for: String.self) { items, _ in
            let identities = items.compactMap(AgentIdentity.fromDragToken)
            guard !identities.isEmpty, identities.count == items.count else { return false }
            do {
                try store.moveAgents(identities, to: department)
                return true
            } catch { model.notice = "移动未保存：\(error.localizedDescription)"; return false }
        }
    }
}

private struct AgentLineupCard: View {
    let profile: AgentProfile
    let selected: Bool
    @ObservedObject var model: AppModel
    @ObservedObject var player: PlaybackController
    let connected: Bool
    let open: () -> Void
    let edit: () -> Void
    var speaking: Bool {
        player.isSpeaking && player.current.map { job in model.store.snapshot.reports.first { $0.id == job.reportID }?.agent == profile.id } == true
    }
    var body: some View {
        let effective = model.store.resolvedProfile(profile)
        let voice = LineupCatalog.voice(of: effective)
        let name = model.displayName(profile)
        VStack(alignment: .leading, spacing: 12) {
            Button(action: open) {
                HStack {
                    Text(profile.avatar.isEmpty ? String(name.prefix(1)) : profile.avatar).font(.title2)
                        .frame(width: 36, height: 36).background(.tint.opacity(0.08), in: RoundedRectangle(cornerRadius: 10))
                    VStack(alignment: .leading) {
                        HStack(spacing: 4) { PlatformBadge(source: profile.id.source); Text(name).font(.headline) }
                        Text("\(model.sourceLabel(profile.id.source)) · \(PlatformInfo.info(for: profile.id.source).speakerKind.rawValue)").font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    if speaking { Image(systemName: "waveform").foregroundStyle(.tint) }
                }
            }.buttonStyle(.plain).help(LineupCatalog.identityTooltip(profile.id))
                .accessibilityLabel("\(model.sourceLabel(profile.id.source))，打开 \(name) 的声音选择器")
                .accessibilityValue(speaking ? "正在播报" : connected ? "来源已连接" : "来源未连接")
            HStack {
                VStack(alignment: .leading) {
                    Text(profile.hasOverrides ? voice.name : "跟随默认").fontWeight(.medium)
                    Text("\(LineupCatalog.languageLabel(voice.language)) · \(LineupCatalog.providerName(voice.provider))").font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                Button { player.preview(profile) } label: { Image(systemName: "play.circle") }
                    .buttonStyle(.plain).help("试听此智能体的声音").accessibilityLabel("试听 \(name) 的声音")
            }
            if effective.voice.allowsFallback { Text("已允许备用声音").font(.caption2).foregroundStyle(.secondary) }
            Divider()
            HStack {
                Label((ProgressChime(rawValue: profile.chime) ?? .bell).label, systemImage: "bell").font(.caption)
                Spacer()
                Image(systemName: speaking ? "waveform" : connected ? "checkmark.circle" : "circle")
                Text(speaking ? "播报中" : connected ? "已连接" : "未连接").font(.caption2)
            }.foregroundStyle(.secondary)
            Label(effective.milestoneRule.effectiveAnnouncement.label, systemImage: effective.milestoneRule.effectiveAnnouncement == .chimeOnly ? "bell" : "star.fill").font(.caption).foregroundStyle(.secondary)
            Button("编辑资料与提示规则", action: edit).font(.caption).buttonStyle(.link)
        }.padding(16).frame(maxWidth: .infinity, alignment: .leading)
            .pearlCard(highlighted: speaking || selected)
            .accessibilityAction(named: "打开声音选择器", open)
            .shadow(color: speaking ? Color.accentColor.opacity(0.1) : .clear, radius: 4)
    }

}

private struct AgentMetadataEditor: View {
    @State var profile: AgentProfile
    let model: AppModel
    @ObservedObject var store: InboxStore
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        Form {
            Text("智能体资料").font(.title2)
            TextField("昵称", text: $profile.name)
            TextField("头像（表情或文字）", text: $profile.avatar)
            Picker("什么时候出声", selection: Binding(get: { profile.milestoneRule.effectiveAnnouncement }, set: { profile.milestoneRule.announcement = $0 })) {
                ForEach(AnnouncementRule.allCases, id: \.self) { Text($0.label).tag($0) }
            }
            TextField("自定义里程碑关键词（逗号分隔）", text: Binding(get: { profile.milestoneRule.keywords.joined(separator: ", ") }, set: {
                profile.milestoneRule.keywords = $0.components(separatedBy: CharacterSet(charactersIn: ",，")).map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
            }))
            Text("里程碑朗读时，★、[里程碑]、milestone 或自定义关键词触发朗读；其他回报只响提示音。").font(.caption)
            Picker("部门", selection: $profile.department) { ForEach(store.departments, id: \.self) { Text($0).tag($0) } }
            DisclosureGroup("高级") { Text(LineupCatalog.identityTooltip(profile.id)).font(.caption).textSelection(.enabled) }
            HStack {
                Button("取消") { dismiss() }
                Spacer()
                Button("保存") {
                    do { try store.update { state in
                        guard let i = state.agents.firstIndex(where: { $0.id == profile.id }) else { throw InboxFailure.missingAgent }
                        state.agents[i].name = profile.name; state.agents[i].avatar = profile.avatar
                        state.agents[i].department = profile.department
                        if store.resolvedProfile(state.agents[i]).milestoneRule != profile.milestoneRule {
                            state.agents[i] = store.resolvedProfile(state.agents[i])
                            state.agents[i].overridesDefaults = true
                            state.agents[i].milestoneRule = profile.milestoneRule
                        }
                    }; dismiss() }
                    catch { model.notice = error.localizedDescription }
                }
            }
        }.padding(24).frame(width: 480)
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
        VStack(alignment: .leading, spacing: 14) {
            Text("\(department) · 预设包").font(.title2)
            Text("按部门内顺序分配不同音色；音色不够时整体不修改。已入队任务保留原声音。").font(.caption).foregroundStyle(.secondary)
            ForEach(presets, id: \.0) { name, voices in
                HStack {
                    VStack(alignment: .leading) { Text(name); Text("\(voices.count) 个音色").font(.caption).foregroundStyle(.secondary) }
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
        }.padding(embedded ? 0 : 24).frame(width: embedded ? nil : 520)
            .onAppear { presets = LineupCatalog.presets }
            .onReceive(NotificationCenter.default.publisher(for: AVSpeechSynthesizer.availableVoicesDidChangeNotification).receive(on: RunLoop.main)) { _ in presets = LineupCatalog.presets }
            .sheet(item: $editingReading) { VoiceEditor(profile: store.resolvedProfile($0), model: model) }
    }
}
