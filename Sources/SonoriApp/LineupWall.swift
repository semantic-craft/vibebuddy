import SwiftUI
import AVFoundation
import SonoriCore

enum LineupSelection: Hashable {
    case all, platform(String), group(String)
}

/// Plain presentation values survive content unloading; the window does not
/// retain its full SwiftUI controls just to remember a filter or inspected row.
@MainActor final class LineupPresentation: ObservableObject {
    @Published var selection: LineupSelection? = .all
    @Published var selected: AgentIdentity?
    @Published var query = ""
    @Published var searchRequest = 0
    @Published var groupName = ""
    @Published var addingGroup = false
    @Published var presetDepartment: String?
    @Published var showEnded = false
}

struct LineupWindow: View {
    @ObservedObject var model: AppModel
    @StateObject private var presentation = LineupPresentation()
    var body: some View {
        ShellWindowContent { LineupView(model: model, presentation: presentation) }
    }
}

struct LineupWall: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    @ObservedObject private var preferences = ShellPreferences.shared
    @Environment(\.openSettings) private var openSettings
    @ObservedObject var presentation: LineupPresentation
    @FocusState private var searchField: LineupSearchField?

    private var platforms: [PlatformInfo] {
        let sources = Set(store.snapshot.agents.map { $0.id.source } + store.snapshot.connections.map(\.kind))
        return PlatformInfo.all.filter { sources.contains($0.source) }
    }
    private var members: [AgentProfile] {
        model.lineupAgents().filter { profile in
            let matches: Bool
            switch presentation.selection {
            case .platform(let source): matches = profile.id.source == source
            case .group(let name): matches = profile.department == name
            default: matches = true
            }
            return matches && (model.isActive(profile, pinned: preferences.isPinned(profile.id)) != presentation.showEnded) && (presentation.query.isEmpty || "\(model.displayName(profile)) \(model.sourceLabel(profile.id.source)) \(LineupCatalog.voice(of: store.resolvedProfile(profile)).name)".localizedCaseInsensitiveContains(presentation.query))
        }
        // Resolve each name once; comparing inside sort recomputed titles O(n log n) times.
        .map { (profile: $0, pinned: preferences.isPinned($0.id), name: model.displayName($0)) }
        .sorted { $0.pinned != $1.pinned ? $0.pinned : $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        .map(\.profile)
    }
    var body: some View {
        // Filter and sort once per render; it was evaluated twice.
        let visible = members
        NavigationSplitView {
            List(selection: $presentation.selection) {
                SonoriActionRow(identifier: AXID.lineup("all"), title: "全部", selected: presentation.selection == .all, activate: { presentation.selection = .all }, listSelection: true) {
                    SidebarEntry(mark: BrandMark(path: nil, symbol: "person.2.fill", tint: .accentColor), title: "全部", count: model.lineupAgents().count) { Text("所有平台") }
                }.tag(LineupSelection.all)
                ForEach(platforms, id: \.source) { platform in
                    SonoriActionRow(identifier: AXID.lineupPlatform(platform.source), title: "筛选 \(platform.name)", selected: presentation.selection == .platform(platform.source), value: platformState(platform).label, activate: { presentation.selection = .platform(platform.source) }, actions: [
                        SonoriRowAction(id: AXID.child(AXID.lineupPlatform(platform.source), "settings"), title: "打开 \(platform.name) 平台设置", symbol: "info.circle") {
                            preferences.panel = .sources; preferences.sourceDetail = platform.source
                            ShellWindowOpener.settings(using: openSettings)
                        }
                    ], listSelection: true) {
                        SidebarEntry(mark: .platform(platform.source), title: platform.name, count: store.snapshot.agents.filter { $0.id.source == platform.source && !$0.id.usesPlatformSpeaker }.count) { platformStatus(platform) }
                    }.tag(LineupSelection.platform(platform.source))
                }
                if !store.lineupGroups.isEmpty {
                    Section("我的分组") {
                        ForEach(store.lineupGroups, id: \.self) { name in
                            SonoriRow { Label(name, systemImage: "folder") }.accessibilityIdentifier(AXID.lineupGroup(name)).tag(LineupSelection.group(name))
                                .contextMenu { Button("套用预设包…") { presentation.presetDepartment = name }.accessibilityIdentifier(AXID.child(AXID.lineupGroup(name), "presets")) }
                                .dropDestination(for: String.self) { tokens, _ in
                                    let ids = tokens.compactMap(AgentIdentity.fromDragToken)
                                    guard !ids.isEmpty, ids.count == tokens.count else { return false }
                                    do { try store.moveAgents(ids, to: name); return true }
                                    catch { model.notice = error.localizedDescription; return false }
                                }
                        }
                    }
                }
            }.buttonStyle(RegularButtonStyle()).accessibilityIdentifier(AXID.lineup("sidebar")).listStyle(.sidebar).environment(\.defaultMinListRowHeight, Theme.Size.row)
                .navigationSplitViewColumnWidth(min: Theme.Size.lineupSidebarMin, ideal: Theme.Size.lineupSidebarIdeal, max: Theme.Size.lineupSidebarMax)
        } detail: {
            // Title, subtitle and search live in the window toolbar; no self-drawn header band.
            VStack(spacing: Theme.Space.none) {
                List(selection: $presentation.selected) {
                    ForEach(LineupSessionGroup.groups(visible), id: \.id) { group in
                        if let title = group.title {
                            DisclosureGroup {
                                ForEach(group.members) { profile in row(profile) }
                            } label: {
                                // Same icon column and insets as member rows so the tree lines up.
                                SonoriRow {
                                    Image(systemName: "folder").frame(width: Theme.Size.tileInline, height: Theme.Size.tileInline).accessibilityHidden(true)
                                    Text("\(title) · \(group.members.count) 个会话").font(Theme.Font.rowTitle).lineLimit(1).truncationMode(.middle)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                }.accessibilityElement(children: .combine).accessibilityIdentifier(AXID.lineupGroup(group.id))
                                    .listRowInsets(Self.rowInsets)
                            }
                        } else {
                            ForEach(group.members) { profile in row(profile) }
                        }
                    }
                }.accessibilityIdentifier(AXID.lineup("list")).listStyle(.inset).environment(\.defaultMinListRowHeight, Theme.Size.row)
                    .overlay {
                        if case .platform(let source) = presentation.selection, !model.sourceEnabled(source) {
                            let platform = PlatformInfo.info(for: source)
                            EmptyState(title: model.awaitsOptIn(source) ? "未启用 · 在设置里打开" : "已停用 · 在设置里打开", symbol: "pause.circle", detail: "\(platform.name) 关闭时不扫描、不接收、不播报，成员不在阵容中显示。", identifier: AXID.lineup("platformDisabled")) {
                                Button("打开 \(platform.name) 设置") { preferences.panel = .sources; preferences.sourceDetail = source; ShellWindowOpener.settings(using: openSettings) }
                                    .accessibilityIdentifier(AXID.lineup("enablePlatform"))
                            }
                        } else if visible.isEmpty {
                            EmptyState(title: presentation.showEnded ? "暂无已结束会话" : "没有匹配的说话者", symbol: "person.2", detail: presentation.showEnded ? "未单独设置或钉住的会话，6 小时无新回报后归入这里。" : "在设置 › 平台接入平台，或调整筛选。", identifier: AXID.lineup("empty")) {
                                Button("查看全部说话者") { presentation.showEnded = false; presentation.selection = .all; presentation.query = "" }
                                    .accessibilityIdentifier(AXID.lineup("resetFilters"))
                                Button("连接平台…") { preferences.panel = .sources; ShellWindowOpener.settings(using: openSettings) }
                                    .accessibilityIdentifier(AXID.lineup("connect"))
                            }
                        }
                    }
                Divider()
                HStack(spacing: Theme.Space.sm) {
                    Picker("会话状态", selection: $presentation.showEnded) {
                        Text("活跃").tag(false); Text("已结束").tag(true)
                    }.accessibilityIdentifier(AXID.lineup("lifecycleFilter")).pickerStyle(.segmented).frame(width: Theme.Size.lineupFilterWidth)
                    StatusDot(color: store.snapshot.paused ? .orange : .green)
                    Text(store.snapshot.paused ? "队列已暂停 · \(store.snapshot.queue.count)" : "队列 \(store.snapshot.queue.count)").font(Theme.Font.meta).foregroundStyle(.secondary)
                        .accessibilityIdentifier(AXID.lineup("queueStatus"))
                    Spacer()
                    if player.isPreviewing {
                        Button("停止试听") { if player.isPreviewing { player.skip() } }
                            .accessibilityLabel("停止声音试听").accessibilityIdentifier(AXID.lineup("stopPreview"))
                    } else if player.current != nil {
                        Text(player.status).accessibilityIdentifier(AXID.lineup("playbackStatus")).accessibilityLabel("朗读状态").accessibilityValue(player.status).font(Theme.Font.meta).foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if let notice = player.fallbackNotice {
                        Label(notice, systemImage: "exclamationmark.triangle").foregroundStyle(.orange).font(Theme.Font.meta).lineLimit(2).help(notice)
                            .accessibilityLabel("备用声音提示").accessibilityValue(notice).accessibilityIdentifier(AXID.lineup("fallbackNotice"))
                    }
                }.padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.sm)
                if !model.notice.isEmpty { Text(model.notice).fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading).accessibilityLabel("接收状态").accessibilityValue(model.notice).accessibilityIdentifier(AXID.lineup("notice")).font(Theme.Font.meta).foregroundStyle(.secondary).padding(.horizontal, Theme.Space.lg).padding(.bottom, Theme.Space.md) }
            }.buttonStyle(RegularButtonStyle()).frame(minWidth: Theme.Size.lineupContentMin)
        }
        // Bordered style is scoped to the columns: on the root it also restyles the
        // system sidebar toggle in the toolbar (the grey plate PR70 tried to hide).
        .font(Theme.Font.body).controlSize(.regular).modifier(AccessibleMotion())
        .navigationSubtitle(player.current == nil ? "\(visible.count) 位" : "\(visible.count) 位 · 正在朗读")
        .inspector(isPresented: Binding(get: { presentation.selected != nil }, set: { if !$0 { presentation.selected = nil } })) {
            if let identity = presentation.selected, let profile = store.snapshot.agents.first(where: { $0.id == identity }) {
                LineupVoiceDrawer(profile: profile, model: model, store: store, player: player, services: model.voiceServices, searchField: $searchField, close: { presentation.selected = nil })
                    .id(identity).inspectorColumnWidth(min: Theme.Size.inspectorMin, ideal: Theme.Size.inspectorIdeal, max: Theme.Size.inspectorMax)
            }
        }
        .navigationTitle("阵容")
        // Pin the title area to the detail column: an opaque window-toolbar plate drawn while
        // the window is key reached left across the column divider and covered the sidebar.
        .toolbarBackground(.hidden, for: .windowToolbar)
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                ToolbarSearchField(text: $presentation.query, focusRequest: presentation.searchRequest)
                    .frame(width: Theme.Size.toolbarSearchWidth)
            }
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    Button("新建分组…") { presentation.addingGroup = true }.accessibilityIdentifier(AXID.lineup("newGroup"))
                    if case .group(let name) = presentation.selection { Button("套用预设包…") { presentation.presetDepartment = name }.accessibilityIdentifier(AXID.child(AXID.lineupGroup(name), "presets")) }
                } label: { Label("打开阵容操作", systemImage: "ellipsis.circle").labelStyle(.iconOnly).font(Theme.Font.icon).hitArea() }.accessibilityLabel("打开阵容操作").accessibilityIdentifier(AXID.lineupActions)
            }
        }
        .alert("新建分组", isPresented: $presentation.addingGroup) {
            TextField("分组名称", text: $presentation.groupName).accessibilityIdentifier(AXID.lineup("groupName"))
            Button("取消", role: .cancel) { presentation.groupName = "" }.accessibilityIdentifier(AXID.lineup("cancelGroup"))
            Button("创建") {
                model.perform { try store.createDepartment(presentation.groupName); presentation.selection = .group(presentation.groupName.trimmingCharacters(in: .whitespacesAndNewlines)); presentation.groupName = "" }
            }.accessibilityIdentifier(AXID.lineup("createGroup")).disabled(presentation.groupName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        } message: { Text("分组只用于筛选；添加成员不会改变声音。") }
        .sheet(isPresented: Binding(get: { presentation.presetDepartment != nil }, set: { if !$0 { presentation.presetDepartment = nil } })) {
            if let department = presentation.presetDepartment { DepartmentPresets(department: department, model: model, store: store) }
        }
        .background(LineupSearchShortcut(search: focusSearch))
        .focusedSceneValue(\.lineupActions, LineupActions(search: focusSearch))
        .onChange(of: presentation.selection) { _, _ in presentation.selected = nil }
        .onChange(of: presentation.selected) { _, identity in
            guard let identity, store.snapshot.agents.first(where: { $0.id == identity })?.isNewSession == true else { return }
            model.perform { try store.update { state in
                if let index = state.agents.firstIndex(where: { $0.id == identity }) { state.agents[index].isNewSession = false }
            } }
        }
        .onChange(of: presentation.showEnded) { _, _ in presentation.selected = nil }
        .task { LineupPreviewFixture.seed(model: model, store: store) }
    }
    private func focusSearch() {
        if presentation.selected == nil { presentation.searchRequest += 1 } else { searchField = .voice }
    }
    static let rowInsets = EdgeInsets(top: Theme.Space.none, leading: Theme.Space.sm, bottom: Theme.Space.none, trailing: Theme.Space.sm)
    private func platformState(_ platform: PlatformInfo) -> (label: String, symbol: String) {
        let states = store.snapshot.connections.filter { $0.kind == platform.source }.map { model.connectionState($0) }
        if !model.sourceEnabled(platform.source) { return (model.awaitsOptIn(platform.source) ? "未启用" : "已停用", "pause.circle") }
        let health = PlatformHealth(states)
        if health.isFailing { return ("出错", "exclamationmark.triangle") }
        if health.connected > 0 { return (health.failed > 0 ? "已连接 · \(health.failed) 条异常" : "已连接", "checkmark.circle") }
        if health.pending > 0 { return ("等待连接", "clock") }
        if store.snapshot.reports.contains(where: { $0.agent.source == platform.source && $0.hookReceipt != nil }) {
            return ("已收到 Hook 回报", "antenna.radiowaves.left.and.right")
        }
        return ("未连接", "minus.circle")
    }
    private func platformStatus(_ platform: PlatformInfo) -> some View {
        let state = platformState(platform)
        let color: Color = state.symbol == "exclamationmark.triangle" ? .orange : state.symbol == "checkmark.circle" ? .green : .secondary
        return HStack(spacing: Theme.Space.xs) { StatusDot(color: color); Text(state.label) }
    }
    private func row(_ profile: AgentProfile) -> some View {
        let effective = store.resolvedProfile(profile)
        let rule = effective.milestoneRule.effectiveAnnouncement
        let isCurrent = player.current.flatMap { job in store.snapshot.reports.first { $0.id == job.reportID }?.agent } == profile.id
        let playback = isCurrent ? (player.isPaused ? "朗读已暂停" : "正在朗读") : profile.automatic ? "自动朗读已开启" : "已静音"
        return SonoriActionRow(identifier: AXID.lineupRow(profile.id.dragToken), title: "检查 \(model.displayName(profile))", selected: presentation.selected == profile.id, value: [playback, profile.isNewSession == true ? "新接收的会话" : "", preferences.isPinned(profile.id) ? "已钉住" : "", rule.label].filter { !$0.isEmpty }.joined(separator: "，"), activate: { presentation.selected = profile.id }, actions: [
            SonoriRowAction(id: AXID.child(AXID.lineupRow(profile.id.dragToken), "preview"), title: "试听 \(model.displayName(profile))", symbol: "play.fill") { player.preview(profile) }
        ]) {
            PlatformBadge(source: profile.id.source, size: Theme.Size.tileInline)
            VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                Text(model.displayName(profile)).font(Theme.Font.rowTitle).lineLimit(1).truncationMode(.tail)
                if let subtitle = model.latestReportSubtitle(profile.id) {
                    Text(subtitle).font(Theme.Font.meta).foregroundStyle(.secondary).lineLimit(1).truncationMode(.tail)
                        .accessibilityIdentifier(AXID.child(AXID.lineupRow(profile.id.dragToken), "subtitle"))
                }
            }.frame(maxWidth: .infinity, alignment: .leading)
            if profile.isNewSession == true {
                Text("新").font(Theme.Font.meta).foregroundStyle(.secondary)
                    .accessibilityIdentifier(AXID.child(AXID.lineupRow(profile.id.dragToken), "new"))
                    .accessibilityLabel("新接收的会话")
            }
            Text(profile.hasOverrides ? LineupCatalog.voice(of: effective).name : "跟随默认").font(Theme.Font.meta).foregroundStyle(.secondary)
                .padding(.horizontal, Theme.Space.sm).padding(.vertical, Theme.Space.xxs)
                .overlay { RoundedRectangle(cornerRadius: Theme.Radius.base, style: .continuous).strokeBorder(Color.primary.opacity(Theme.Opacity.border), lineWidth: Theme.Size.stroke) }
            if isCurrent { Label(playback, systemImage: player.isPaused ? "pause.circle" : "waveform").font(Theme.Font.body) }
            if !profile.automatic { Label("已静音", systemImage: "speaker.slash").font(Theme.Font.body) }
            if preferences.isPinned(profile.id) { Image(systemName: "pin.fill").accessibilityLabel("已钉住") }
            // Fixed trailing columns keep rule icons and times aligned across rows.
            Image(systemName: rule == .chimeOnly ? "bell" : rule == .milestones ? "star" : "text.bubble")
                .frame(width: Theme.Size.tileInline)
                .help(rule.label).accessibilityLabel(rule.label)
            Group {
                if let date = model.latestReportDate(profile.id) {
                    RelativeTimeLabel(date: date, identifier: AXID.child(AXID.lineupRow(profile.id.dragToken), "time")).help(model.latestReport(profile.id).map { "最近回报：\($0.title)" } ?? "最近回报时间")
                } else { Text("暂无回报") }
            }.font(Theme.Font.meta).monospacedDigit().foregroundStyle(.secondary).lineLimit(1)
                .frame(width: Theme.Size.lineupTimeColumn, alignment: .trailing)
        }
            .listRowInsets(Self.rowInsets)
            .listRowSeparator(.hidden).tag(profile.id).help(LineupCatalog.identityTooltip(profile.id))
            .draggable(profile.id.dragToken)
            .contextMenu {
                Button("检查说话者") { presentation.selected = profile.id }.accessibilityIdentifier(AXID.child(AXID.lineupRow(profile.id.dragToken), "inspect"))
                Menu("添加到分组") {
                    ForEach(store.lineupGroups, id: \.self) { name in
                        Button(name) { model.perform { try store.moveAgent(profile.id, to: name) } }.accessibilityIdentifier(AXID.child(AXID.lineupRow(profile.id.dragToken), "group.\(name)"))
                    }
                    if store.lineupGroups.isEmpty { Text("请先新建分组") }
                }
                if store.lineupGroups.contains(profile.department) {
                    Button("移出分组") { model.perform { try store.moveAgent(profile.id, to: "未分组") } }.accessibilityIdentifier(AXID.child(AXID.lineupRow(profile.id.dragToken), "removeGroup"))
                }
                Button(preferences.isPinned(profile.id) ? "取消钉住" : "钉住") { preferences.setPinned(!preferences.isPinned(profile.id), for: profile.id) }.accessibilityIdentifier(AXID.child(AXID.lineupRow(profile.id.dragToken), "pin"))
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
        var indexByKey: [String: Int] = [:]
        for profile in profiles {
            let workspace = PlatformInfo.info(for: profile.id.source).isShortLived ? LineupCatalog.workspace(of: profile.id) : nil
            let key = workspace == nil ? profile.id.dragToken : AgentIdentity(source: profile.id.source, accountScope: profile.id.accountScope, stableAgentID: "").dragToken
            if let index = indexByKey[key] { result[index].members.append(profile) }
            else { indexByKey[key] = result.count; result.append(Self(id: key, title: workspace, members: [profile])) }
        }
        return result
    }
}

struct DepartmentPresets: View {
    let department: String
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @Environment(\.dismiss) private var dismiss
    var embedded = false
    private var presets: [(String, [LineupVoice])] { model.voiceDirectory.snapshot.presets }
    @State private var conflicts: [AgentIdentity] = []
    @State private var editingReading: AgentProfile?
    @State private var errorMessage: String?
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.lg) {
            SectionHeader(title: "\(department) · 预设包").accessibilityIdentifier(AXID.lineup("presetHeading"))
            Text("仅在套用时为组内成员设置独立音色；移动分组不会改声音。").font(Theme.Font.body).foregroundStyle(.secondary).accessibilityIdentifier(AXID.lineup("presetHelp"))
            ForEach(presets, id: \.0) { name, voices in
                SonoriRow {
                    VStack(alignment: .leading, spacing: Theme.Space.xs) { Text(name); Text("\(voices.count) 个音色").font(Theme.Font.body).foregroundStyle(.secondary) }
                    Spacer()
                    Button("套用") {
                        do {
                            guard let current = model.voiceDirectory.snapshot.presets.first(where: { $0.0 == name }) else { throw LineupFailure.unavailableVoice }
                            try model.voiceDirectory.ensureAvailable(current.1)
                            try store.applyPreset(current.1, to: department)
                            conflicts = []; errorMessage = nil
                            model.notice = "已为 \(department) 分配不重复音色。"
                            if !embedded { dismiss() }
                        } catch {
                            if case LineupFailure.languageConflict(let identities) = error { conflicts = identities }
                            else { conflicts = [] }
                            errorMessage = error.localizedDescription
                        }
                    }.accessibilityIdentifier(AXID.child(AXID.lineupPreset(name), "apply"))
                }.accessibilityIdentifier(AXID.lineupPreset(name))
            }
            if let errorMessage { Text(errorMessage).foregroundStyle(.secondary).accessibilityIdentifier(AXID.lineup("presetError")) }
            ForEach(conflicts, id: \.self) { identity in
                if let profile = store.snapshot.agents.first(where: { $0.id == identity }) {
                    Button("调整 \(model.displayName(profile)) 的朗读设置…") { editingReading = profile }
                        .accessibilityIdentifier(AXID.child(AXID.lineupRow(identity.dragToken), "presetReading"))
                        .help("\(identity.source) · \(identity.accountScope) · \(identity.stableAgentID)")
                }
            }
            if !embedded { Button("关闭") { dismiss() }.accessibilityIdentifier(AXID.lineup("closePresets")) }
        }.padding(embedded ? Theme.Space.none : Theme.Space.xl).frame(width: embedded ? nil : Theme.Size.presetWidth).font(Theme.Font.body).controlSize(.regular).modifier(AccessibleMotion()).buttonStyle(RegularButtonStyle())
            .sheet(item: $editingReading) { VoiceEditor(profile: store.resolvedProfile($0), model: model) }
    }
}
