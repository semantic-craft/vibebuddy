import SwiftUI
import AVFoundation
import SonoriCore

enum LineupSelection: Hashable {
    case all, platform(String), group(String)
}

struct LineupWall: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var player: PlaybackController
    @ObservedObject private var preferences = ShellPreferences.shared
    @Environment(\.openSettings) private var openSettings
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var selection: LineupSelection? = .all
    @State private var selected: AgentIdentity?
    /// The row to scroll into view once the menu's requested speaker is selected (#309).
    @State private var scrollTarget: AgentIdentity?
    @State private var query = ""
    @State private var searchRequest = 0
    @FocusState private var searchField: LineupSearchField?
    @State private var groupName = ""
    @State private var addingGroup = false
    @State private var presetDepartment: String?
    @State private var showEnded = false

    private var platforms: [Platform] {
        let sources = Set(store.snapshot.agents.map { $0.id.source })
        return Platform.all.filter { sources.contains($0.id) }
    }
    private var members: [AgentProfile] { members(ended: showEnded) }
    private func members(ended: Bool) -> [AgentProfile] {
        model.lineupAgents().filter { profile in
            let matches: Bool
            switch selection {
            case .platform(let source): matches = profile.id.source == source
            case .group(let name): matches = profile.department == name
            default: matches = true
            }
            return matches && (model.isActive(profile, pinned: preferences.isPinned(profile.id)) != ended) && (query.isEmpty || "\(model.displayName(profile)) \(model.sourceLabel(profile.id.source)) \(LineupCatalog.voice(of: store.resolvedProfile(profile)).name)".localizedCaseInsensitiveContains(query))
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
            List(selection: $selection) {
                SonoriActionRow(identifier: AXID.lineup("all"), title: "全部", selected: selection == .all, activate: { selection = .all }, listSelection: true) {
                    SidebarEntry(mark: BrandMark(path: nil, symbol: "person.2.fill", tint: .accentColor), title: "全部", count: model.lineupAgents().count) { Text("所有平台") }
                }.tag(LineupSelection.all)
                ForEach(platforms) { platform in
                    SonoriActionRow(identifier: AXID.lineupPlatform(platform.id), title: "筛选 \(platform.name)", selected: selection == .platform(platform.id), value: platformLink(platform).label, activate: { selection = .platform(platform.id) }, actions: [
                        SonoriRowAction(id: AXID.child(AXID.lineupPlatform(platform.id), "settings"), title: "打开 \(platform.name) 平台设置", symbol: "info.circle") {
                            openPlatformSettings(platform.id)
                        }
                    ], listSelection: true) {
                        SidebarEntry(mark: .platform(platform.id), title: platform.name, count: store.snapshot.agents.filter { $0.id.source == platform.id && !$0.id.isMergedSession }.count) { platformStatus(platform) }
                    }.tag(LineupSelection.platform(platform.id))
                }
                if !store.lineupGroups.isEmpty {
                    Section("我的分组") {
                        ForEach(store.lineupGroups, id: \.self) { name in
                            SonoriRow { Label(name, systemImage: "folder") }.accessibilityIdentifier(AXID.lineupGroup(name)).tag(LineupSelection.group(name))
                                .contextMenu { Button("套用预设包…") { presetDepartment = name }.accessibilityIdentifier(AXID.child(AXID.lineupGroup(name), "presets")) }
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
                // Above the table rather than a row in it: the card is not selectable and changes height.
                .safeAreaInset(edge: .top, spacing: Theme.Space.none) { setupProgress.padding(.horizontal, Theme.Space.sm).padding(.bottom, Theme.Space.sm) }
                .navigationSplitViewColumnWidth(min: Theme.Size.lineupSidebarMin, ideal: Theme.Size.lineupSidebarIdeal, max: Theme.Size.lineupSidebarMax)
        } detail: {
            // Title, subtitle and search live in the window toolbar; no self-drawn header band.
            VStack(spacing: Theme.Space.none) {
                lifecycleBar(visible: visible.count)
                Divider()
                ScrollViewReader { proxy in
                    List(selection: $selected) {
                        // 「平台 › 项目」: one section per platform, one row per project (or platform) speaker.
                        ForEach(Self.platformSections(visible), id: \.source) { section in
                            Section {
                                ForEach(section.members) { profile in row(profile) }
                            } header: {
                                HStack(spacing: Theme.Space.sm) {
                                    PlatformBadge(source: section.source, size: Theme.Size.tileInline)
                                    Text(Platform.display(section.source).name).font(Theme.Font.rowTitle)
                                    Spacer()
                                    let muted = section.members.filter { store.isMuted($0.id) }.count
                                    Text(muted > 0 ? "\(section.members.count) 个声音配置 · \(muted) 个已静音" : "\(section.members.count) 个声音配置").font(Theme.Font.meta).foregroundStyle(.secondary)
                                }.accessibilityElement(children: .combine).accessibilityIdentifier(AXID.lineupPlatformSection(section.source))
                            }
                        }
                    }.accessibilityIdentifier(AXID.lineup("list")).listStyle(.inset).environment(\.defaultMinListRowHeight, Theme.Size.row)
                        .overlay {
                            if case .platform(let source) = selection, !model.sourceEnabled(source) {
                                let platform = Platform.display(source)
                                EmptyState(title: model.awaitsOptIn(source) ? "未启用 · 在设置里打开" : "已停用 · 在设置里打开", symbol: "pause.circle", detail: "\(platform.name) 关闭时不扫描、不接收、不播报，成员不在阵容中显示。", identifier: AXID.lineup("platformDisabled")) {
                                    Button("打开 \(platform.name) 设置") { preferences.panel = .sources; preferences.sourceDetail = source; ShellWindowOpener.settings(using: openSettings) }
                                        .accessibilityIdentifier(AXID.lineup("enablePlatform"))
                                }
                            } else if visible.isEmpty {
                                EmptyState(title: showEnded ? "暂无已结束会话" : "没有匹配的说话者", symbol: "person.2", detail: showEnded ? "未单独设置或钉住的会话，6 小时无新回报后归入这里。" : "在设置 › 平台接入平台，或调整筛选。", identifier: AXID.lineup("empty")) {
                                    Button("查看全部说话者") { showEnded = false; selection = .all; query = "" }
                                        .accessibilityIdentifier(AXID.lineup("resetFilters"))
                                    Button("连接平台…") { preferences.panel = .sources; ShellWindowOpener.settings(using: openSettings) }
                                        .accessibilityIdentifier(AXID.lineup("connect"))
                                }
                            }
                        }
                    .onChange(of: scrollTarget) { _, identity in
                        guard let identity else { return }
                        proxy.scrollTo(identity, anchor: .center)
                        scrollTarget = nil
                    }
                }
            }.buttonStyle(RegularButtonStyle()).frame(minWidth: Theme.Size.lineupContentMin)
                // An action's outcome rises over the list for a few seconds (#322); the receive
                // standing stays in the sidebar's platform cards, so the footer is otherwise empty.
                .overlay(alignment: .bottom) { noticeToast }
                .animation(Theme.Motion.or(Theme.Motion.normal, reduce: reduceMotion), value: model.notice)
        }
        // Bordered style is scoped to the columns: on the root it also restyles the
        // system sidebar toggle in the toolbar (the grey plate PR70 tried to hide).
        .font(Theme.Font.body).controlSize(.regular).modifier(AccessibleMotion())
        .navigationSubtitle(Self.subtitle(count: visible.count, muted: store.announcements.mutedSpeakers.count, speaking: player.current != nil))
        .inspector(isPresented: Binding(get: { selected != nil }, set: { if !$0 { selected = nil } })) {
            if let identity = selected, let profile = store.snapshot.agents.first(where: { $0.id == identity }) {
                LineupVoiceDrawer(profile: profile, model: model, store: store, player: player, services: model.voiceServices, searchField: $searchField, close: { selected = nil })
                    .id(identity).inspectorColumnWidth(min: Theme.Size.inspectorMin, ideal: Theme.Size.inspectorIdeal, max: Theme.Size.inspectorMax)
            }
        }
        .navigationTitle("阵容")
        // Pin the title area to the detail column: an opaque window-toolbar plate drawn while
        // the window is key reached left across the column divider and covered the sidebar.
        .toolbarBackground(.hidden, for: .windowToolbar)
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                ToolbarSearchField(text: $query, focusRequest: searchRequest)
                    .frame(width: Theme.Size.toolbarSearchWidth)
            }
            // Plain buttons, not a one-item 「⋯」 menu (#322); 套用预设包 appears with a group.
            ToolbarItem(placement: .primaryAction) {
                Button { addingGroup = true } label: { Label("新建分组…", systemImage: "folder.badge.plus").labelStyle(.iconOnly).font(Theme.Font.icon).hitArea() }
                    .help("新建分组").accessibilityLabel("新建分组").accessibilityIdentifier(AXID.lineup("newGroup"))
            }
            if case .group(let name) = selection {
                ToolbarItem(placement: .primaryAction) {
                    Button { presetDepartment = name } label: { Label("套用预设包…", systemImage: "wand.and.stars").labelStyle(.iconOnly).font(Theme.Font.icon).hitArea() }
                        .help("为「\(name)」套用预设包").accessibilityLabel("套用预设包").accessibilityIdentifier(AXID.child(AXID.lineupGroup(name), "presets"))
                }
            }
        }
        .alert("新建分组", isPresented: $addingGroup) {
            TextField("分组名称", text: $groupName).accessibilityIdentifier(AXID.lineup("groupName"))
            Button("取消", role: .cancel) { groupName = "" }.accessibilityIdentifier(AXID.lineup("cancelGroup"))
            Button("创建") {
                model.perform { try store.createDepartment(groupName); selection = .group(groupName.trimmingCharacters(in: .whitespacesAndNewlines)); groupName = "" }
            }.accessibilityIdentifier(AXID.lineup("createGroup")).disabled(groupName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        } message: { Text("分组只用于筛选；添加成员不会改变声音。") }
        .sheet(isPresented: Binding(get: { presetDepartment != nil }, set: { if !$0 { presetDepartment = nil } })) {
            if let department = presetDepartment { DepartmentPresets(department: department, model: model, store: store) }
        }
        .background(LineupSearchShortcut(search: focusSearch))
        .focusedSceneValue(\.lineupActions, LineupActions(search: focusSearch))
        .onChange(of: selection) { _, _ in selected = nil; showRequestedSpeaker() }
        .onChange(of: selected) { _, identity in
            guard let identity else { return }
            model.perform { try store.acknowledgeNewSession(identity) }
        }
        .onChange(of: showEnded) { _, _ in selected = nil; showRequestedSpeaker() }
        .onChange(of: preferences.lineupFocus, initial: true) { _, _ in showRequestedSpeaker() }
        .task { LineupPreviewFixture.seed(model: model, store: store) }
    }
    static func subtitle(count: Int, muted: Int, speaking: Bool) -> String {
        [count.description + " 个声音配置", muted > 0 ? "\(muted) 个项目已静音" : "", speaking ? "正在朗读" : ""].filter { !$0.isEmpty }.joined(separator: " · ")
    }
    /// Selects the speaker the menu asked for (#309): filters that hide it change first, and the
    /// selection lands once they show it, after `selection`'s own change handler has run.
    private func showRequestedSpeaker() {
        guard let identity = preferences.lineupFocus, let profile = store.snapshot.agents.first(where: { $0.id == identity }) else { return }
        let filters = Self.filters(showing: identity, selection: selection, showEnded: showEnded, active: model.isActive(profile, pinned: preferences.isPinned(identity)))
        if filters.selection != selection || filters.showEnded != showEnded { query = ""; selection = filters.selection; showEnded = filters.showEnded; return }
        query = ""; selected = identity; scrollTarget = identity; preferences.lineupFocus = nil
    }
    /// The platform filter stays when it already matches; the lifecycle segment follows the speaker.
    static func filters(showing identity: AgentIdentity, selection: LineupSelection?, showEnded: Bool, active: Bool) -> (selection: LineupSelection?, showEnded: Bool) {
        let keep = if case .platform(let source) = selection { source == identity.source } else { selection == .all }
        return (keep ? selection : .all, !active)
    }
    private func focusSearch() {
        if selected == nil { searchRequest += 1 } else { searchField = .voice }
    }
    static let rowInsets = EdgeInsets(top: Theme.Space.none, leading: Theme.Space.sm, bottom: Theme.Space.none, trailing: Theme.Space.sm)
    private func platformLink(_ platform: Platform) -> PlatformLink { PlatformLink.resolve(platform, model: model, store: store) }
    @ViewBuilder private var noticeToast: some View {
        if !model.notice.isEmpty {
            Button { model.notice = "" } label: {
                Text(model.notice).font(Theme.Font.body).foregroundStyle(.primary).lineLimit(2).multilineTextAlignment(.leading)
                    .padding(.horizontal, Theme.Space.md).padding(.vertical, Theme.Space.sm)
                    .background(Theme.Surface.card, in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
                    .overlay { RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous).strokeBorder(Color.primary.opacity(Theme.Opacity.border), lineWidth: Theme.Size.stroke) }
                    .contentShape(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
            }
            .buttonStyle(.plain).padding(Theme.Space.lg).help("点击关闭")
            .accessibilityLabel("操作结果").accessibilityValue(model.notice).accessibilityHint("关闭这条提示")
            .accessibilityIdentifier(AXID.lineup("notice"))
            .transition(.move(edge: .bottom).combined(with: .opacity))
        }
    }
    private func platformStatus(_ platform: Platform) -> some View {
        let link = platformLink(platform)
        let color: Color = switch link { case .hookReceived: .green; default: .secondary }
        return HStack(spacing: Theme.Space.xs) { StatusDot(color: color); Text(link.label) }
    }
    /// Above the list: active/ended with counts, then what is being read and the queue.
    private func lifecycleBar(visible: Int) -> some View {
        let other = members(ended: !showEnded).count
        return HStack(spacing: Theme.Space.md) {
            CountSegmented(selection: $showEnded, items: [
                .init(id: false, title: "使用中", count: showEnded ? other : visible, spokenCount: "\(showEnded ? other : visible) 个声音配置", identifier: AXID.child(AXID.lineup("lifecycleFilter"), "active")),
                .init(id: true, title: "不活跃", count: showEnded ? visible : other, spokenCount: "\(showEnded ? visible : other) 个声音配置", identifier: AXID.child(AXID.lineup("lifecycleFilter"), "ended"))
            ], countStyle: .plain, label: "声音配置状态", identifier: AXID.lineup("lifecycleFilter"))
            .frame(width: Theme.Size.lineupFilterWidth)
            Spacer(minLength: Theme.Space.sm)
            if let notice = player.fallbackNotice {
                Label(notice, systemImage: "exclamationmark.triangle").foregroundStyle(Theme.Surface.caution).font(Theme.Font.meta).lineLimit(2).help(notice)
                    .accessibilityLabel("备用声音提示").accessibilityValue(notice).accessibilityIdentifier(AXID.lineup("fallbackNotice"))
            }
            if player.isPreviewing {
                Button("停止试听") { if player.isPreviewing { player.skip() } }
                    .accessibilityLabel("停止声音试听").accessibilityIdentifier(AXID.lineup("stopPreview"))
            } else if player.current != nil {
                HStack(spacing: Theme.Space.xs) {
                    PhaseDot(indicator: player.phase.indicator)
                    Text(player.status).lineLimit(1).truncationMode(.middle)
                }
                .font(Theme.Font.meta).foregroundStyle(.secondary)
                .accessibilityElement(children: .ignore)
                .accessibilityIdentifier(AXID.lineup("playbackStatus")).accessibilityLabel("朗读状态").accessibilityValue(player.status)
            }
            HStack(spacing: Theme.Space.xs) {
                StatusDot(color: store.snapshot.paused ? Theme.Surface.caution : .green)
                Text(store.snapshot.paused ? "队列已暂停 · \(store.snapshot.queue.count)" : "队列 \(store.snapshot.queue.count)")
            }
            .font(Theme.Font.meta).foregroundStyle(.secondary).fixedSize()
            .accessibilityElement(children: .combine).accessibilityIdentifier(AXID.lineup("queueStatus"))
        }
        .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.sm)
    }
    private func openPlatformSettings(_ source: String) {
        preferences.panel = .sources; preferences.sourceDetail = source
        ShellWindowOpener.settings(using: openSettings)
    }
    /// Sidebar card while some listed platform still needs a step (affectui progress-tracker).
    @ViewBuilder private var setupProgress: some View {
        if let progress = LineupSetupProgress(platforms.map { ($0, platformLink($0)) }) {
            VStack(alignment: .leading, spacing: Theme.Space.sm) {
                HStack(alignment: .firstTextBaseline) {
                    Text("已接入 \(progress.linked)/\(progress.total) 个平台").font(Theme.Font.emphasis)
                    Spacer()
                    Text("\(progress.linked * 100 / progress.total)%").font(Theme.Font.meta).monospacedDigit().foregroundStyle(.secondary)
                }
                ProgressView(value: Double(progress.linked), total: Double(progress.total)).progressViewStyle(.linear)
                    .accessibilityLabel("平台接入进度").accessibilityValue("已接入 \(progress.linked) 个，共 \(progress.total) 个")
                Button { openPlatformSettings(progress.next.platform.id) } label: {
                    Label(progress.nextStep, systemImage: "chevron.right").labelStyle(TrailingIconLabelStyle())
                }
                // A link in a sidebar card must not be where keyboard focus starts (#239).
                .buttonStyle(.link).font(Theme.Font.meta).focusable(false)
                .accessibilityIdentifier(AXID.lineup("setupNext"))
            }
            .padding(Theme.Space.md)
            .background(Theme.Surface.card, in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
            .overlay {
                RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous)
                    .strokeBorder(Color.primary.opacity(Theme.Opacity.border), lineWidth: Theme.Size.stroke)
            }
            .accessibilityElement(children: .contain).accessibilityIdentifier(AXID.lineup("setup"))
        }
    }
    /// Speakers in platform display order; a section only for platforms with a visible speaker.
    static func platformSections(_ profiles: [AgentProfile]) -> [(source: String, members: [AgentProfile])] {
        let order = Dictionary(uniqueKeysWithValues: Platform.all.enumerated().map { ($1.id, $0) })
        let grouped = Dictionary(grouping: profiles, by: \.id.source)
        return grouped.keys.sorted { (order[$0] ?? Int.max, $0) < (order[$1] ?? Int.max, $1) }.map { ($0, grouped[$0] ?? []) }
    }
    /// The mute switch of a project (or platform) speaker: a model value, kept outside the row's button.
    private func muteSwitch(_ profile: AgentProfile) -> some View {
        let muted = store.isMuted(profile.id)
        let name = model.displayName(profile)
        return Toggle("静音 \(name)", isOn: Binding(get: { store.isMuted(profile.id) }, set: { value in model.perform { try store.setMuted(value, speaker: profile.id) } }))
            .toggleStyle(.switch).labelsHidden().controlSize(.regular).hitArea()
            .accessibilityLabel("静音 \(name)").accessibilityValue(muted ? "已静音，回报只记不播" : "播报")
            .accessibilityIdentifier(AXID.child(AXID.lineupRow(profile.id.dragToken), "mute"))
            .accessibilityAction { model.perform { try store.setMuted(!muted, speaker: profile.id) } }
            .help(muted ? "已静音：这个项目的回报只记不播" : "静音这个项目：回报只记不播")
    }
    private func row(_ profile: AgentProfile) -> some View {
        let effective = store.resolvedProfile(profile)
        let voiceSource = store.voiceSource(of: profile)
        let speakerName: (AgentIdentity) -> String = { id in store.snapshot.agents.first { $0.id == id }.map(model.displayName) ?? model.sourceLabel(id.source) }
        let muted = store.isMuted(profile.id)
        let rule = effective.milestoneRule.effectiveAnnouncement
        let isCurrent = player.current.flatMap { job in store.snapshot.reports.first { $0.id == job.reportID }?.agent } == profile.id
        let standing = SpeakerStanding(automatic: profile.automatic, muted: muted, reading: isCurrent ? (player.isPaused ? .paused : .reading) : nil)
        let voiceName = LineupCatalog.voice(of: effective).name
        return HStack(spacing: Theme.Space.xs) {
        SonoriActionRow(identifier: AXID.lineupRow(profile.id.dragToken), title: "选择 \(model.displayName(profile))", selected: selected == profile.id, value: [standing.spoken, profile.isNewSession == true ? "新接收的会话" : "", preferences.isPinned(profile.id) ? "已钉住" : "", InheritanceCopy.voiceValue(source: voiceSource, voice: voiceName, speakerName: speakerName, isPlatformSpeaker: profile.id.isPlatformSpeaker), rule.label].filter { !$0.isEmpty }.joined(separator: "，"), activate: { selected = profile.id }, actions: [
            SpeakerPreview(profile: profile, player: player, model: model).rowAction(id: AXID.child(AXID.lineupRow(profile.id.dragToken), "preview"))
        ]) {
            PlatformBadge(source: profile.id.source, size: Theme.Size.tileInline)
            VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                Text((profile.id.isProjectSpeaker ? "项目 · " : "平台 · ") + model.displayName(profile)).font(Theme.Font.rowTitle).lineLimit(1).truncationMode(.tail)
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
            Text(InheritanceCopy.voiceChip(source: voiceSource, voice: voiceName, speakerName: speakerName, isPlatformSpeaker: profile.id.isPlatformSpeaker)).font(Theme.Font.meta).foregroundStyle(.secondary)
                .padding(.horizontal, Theme.Space.sm).padding(.vertical, Theme.Space.xxs)
                .overlay { RoundedRectangle(cornerRadius: Theme.Radius.base, style: .continuous).strokeBorder(Color.primary.opacity(Theme.Opacity.border), lineWidth: Theme.Size.stroke) }
            // One standing per row (#318): 正在朗读 › 已静音 · 只记不播 › 手动朗读; automatic rows stay quiet.
            if isCurrent {
                HStack(spacing: Theme.Space.xs) { PhaseDot(indicator: player.phase.indicator); Text(standing.label ?? "") }
                    .font(Theme.Font.meta).foregroundStyle(Color.accentColor)
            } else if let label = standing.label {
                Label(label, systemImage: standing.symbol).font(Theme.Font.meta).foregroundStyle(.secondary).lineLimit(1).fixedSize()
                    .accessibilityIdentifier(AXID.child(AXID.lineupRow(profile.id.dragToken), "standing"))
            }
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
            if profile.id.isProjectSpeaker || profile.id.isPlatformSpeaker { muteSwitch(profile) }
        }
            .listRowInsets(Self.rowInsets)
            // The speaker being read keeps a faint accent band, so it is found without scanning for the label.
            .listRowBackground(isCurrent ? RoundedRectangle(cornerRadius: Theme.Radius.base, style: .continuous)
                .fill(Color.accentColor.opacity(Theme.Opacity.hover)).padding(.horizontal, Theme.Space.sm) : nil)
            .listRowSeparator(.hidden).tag(profile.id).help(LineupCatalog.identityTooltip(profile.id))
            .opacity(muted && !isCurrent ? Theme.Opacity.mutedRow : Theme.Opacity.visible)
            .draggable(profile.id.dragToken)
            .contextMenu {
                Button("设置音色") { selected = profile.id }.accessibilityIdentifier(AXID.child(AXID.lineupRow(profile.id.dragToken), "inspect"))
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
                if profile.id.isProjectSpeaker || profile.id.isPlatformSpeaker {
                    Button(muted ? "恢复播报" : "静音此项目") { model.perform { try store.setMuted(!muted, speaker: profile.id) } }
                }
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
            let key = profile.id.dragToken
            if let index = indexByKey[key] { result[index].members.append(profile) }
            else { indexByKey[key] = result.count; result.append(Self(id: key, title: nil, members: [profile])) }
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
                    // A container element of its own, so the row's identifier stops replacing the button's (#328).
                }.accessibilityElement(children: .contain).accessibilityIdentifier(AXID.lineupPreset(name))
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

/// Title first, icon after, for "下一步 ›" links.
struct TrailingIconLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: Theme.Space.xxs) { configuration.title; configuration.icon.imageScale(.small) }
    }
}
