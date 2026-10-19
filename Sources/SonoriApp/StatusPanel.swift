import SwiftUI
import SonoriCore

/// The four chains the status page groups its facts into; raw values are `StatusFact.section`.
enum StatusSection: String, CaseIterable, Identifiable {
    case host = "本机与保活", bridge = "接收与桥接", execution = "模型与执行", health = "运行健康"
    var id: String { rawValue }
}

/// Count chips above the chains: each narrows the rows to one kind of problem.
enum StatusFilter: String, CaseIterable, Identifiable {
    case all, mismatch, unknown, breach
    var id: String { rawValue }
    var title: String {
        switch self { case .all: "全部"; case .mismatch: "不一致"; case .unknown: "未知"; case .breach: "超限" }
    }
}

/// What the page shows for a filter and chain, from the dashboard's typed states only.
struct StatusOverview {
    let facts: [StatusFact]
    let health: [HealthMetric]

    func count(_ filter: StatusFilter) -> Int {
        switch filter {
        case .all: facts.count + health.count
        case .mismatch: facts.filter { $0.state == .mismatch }.count
        case .unknown: facts.filter { $0.state == .unknown }.count
        case .breach: health.filter(\.isBreached).count
        }
    }
    /// Problems on a chain's tab: mismatches, or breached limits for runtime health.
    func issues(in section: StatusSection) -> Int {
        section == .health ? health.filter(\.isBreached).count : facts.filter { $0.section == section.rawValue && $0.state == .mismatch }.count
    }
    func facts(in section: StatusSection, filter: StatusFilter) -> [StatusFact] {
        facts.filter { $0.section == section.rawValue && matches($0.state, filter) }
    }
    func metrics(filter: StatusFilter) -> [HealthMetric] {
        switch filter { case .all: health; case .breach: health.filter(\.isBreached); case .mismatch, .unknown: [] }
    }
    /// Picking a chip keeps the current chain when it has matching rows, otherwise moves to the first chain that does.
    func section(for filter: StatusFilter, from current: StatusSection) -> StatusSection {
        guard filter != .all, !hasRows(in: current, filter: filter) else { return current }
        return StatusSection.allCases.first { hasRows(in: $0, filter: filter) } ?? current
    }
    private func hasRows(in section: StatusSection, filter: StatusFilter) -> Bool {
        section == .health ? !metrics(filter: filter).isEmpty : !facts(in: section, filter: filter).isEmpty
    }
    private func matches(_ state: EvidenceState, _ filter: StatusFilter) -> Bool {
        switch filter { case .all: true; case .mismatch: state == .mismatch; case .unknown: state == .unknown; case .breach: false }
    }
}

struct StatusPanel: View {
    @ObservedObject var dashboard: StatusDashboard
    @State private var section = StatusSection.host
    @State private var filter = StatusFilter.all
    @State private var darkPreview = false
    @State private var expandedFacts: Set<String> = []
    var body: some View {
        let overview = StatusOverview(facts: dashboard.facts, health: dashboard.health)
        VStack(alignment: .leading, spacing: Theme.Space.none) {
            VStack(alignment: .leading, spacing: Theme.Space.sm) {
                if dashboard.isolated {
                    Text("隔离预览 · 全部为合成数据").font(Theme.Font.meta).foregroundStyle(.secondary)
                }
                StatusFilterChips(selection: Binding(get: { filter }, set: { picked in
                    filter = picked
                    section = overview.section(for: picked, from: section)
                    // A mismatch is what the user came to fix, so open its expected/fix details (#194).
                    if picked == .mismatch { expandedFacts.formUnion(overview.facts(in: section, filter: .mismatch).map(\.id)) }
                }), count: overview.count)
                StatusSectionPicker(selection: $section, issues: overview.issues)
            }
            .padding(.horizontal, Theme.Space.xl).padding(.top, Theme.Space.md).padding(.bottom, Theme.Space.xs)
            Form {
                switch section {
                case .host:
                    Section {
                        Toggle("任务期间保持 Mac 清醒", isOn: $dashboard.keepAwake).accessibilityIdentifier("sonori.status.awake")
                        Toggle("我确认还有外部任务运行", isOn: $dashboard.manualTaskActive).disabled(!dashboard.keepAwake)
                            .padding(.leading, Theme.Space.lg)
                    } header: { Text("保活") } footer: {
                        Text("待播、播报或你确认的任务结束约 2 分钟后释放。屏幕仍可休眠，不接管 Amphetamine。")
                    }
                    factSection("观察", overview.facts(in: section, filter: filter))
                case .bridge, .execution:
                    factSection(section == .bridge ? "接收" : "执行", overview.facts(in: section, filter: filter))
                case .health:
                    healthSection(overview.metrics(filter: filter))
                }
                Section {
                    Toggle("状态变化时提示音", isOn: $dashboard.soundEnabled).accessibilityIdentifier("sonori.status.sound")
                    Toggle("只读本机 Yobiru 与 Magpie 配置", isOn: $dashboard.readConfiguration).accessibilityIdentifier("sonori.status.config")
                    if dashboard.isolated {
                        Toggle("深色隔离外观", isOn: $darkPreview)
                            .onChange(of: darkPreview) { _, dark in NSApp.appearance = NSAppearance(named: dark ? .darkAqua : .aqua) }
                    }
                } header: { Text("记录与提示") } footer: {
                    VStack(alignment: .leading, spacing: Theme.Space.xs) {
                        Text("变化稳定 5 秒后记录；提示最多每分钟一次，勿扰和播报中静音。JSON 仅变化时写，台账不自动改 LESSONS。")
                        if let error = dashboard.error { Text(error).foregroundStyle(.orange) }
                    }
                }
            }
            .formStyle(.grouped)
            .mask(ScrollEdgeFade())
        }
        .font(Theme.Font.body)
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("导出台账…") { dashboard.exportMarkdown() }.accessibilityIdentifier("sonori.status.export")
            }
        }
        .onAppear { dashboard.panelAppeared() }
        .onDisappear { dashboard.panelDisappeared() }
    }

    @ViewBuilder private func factSection(_ title: String, _ facts: [StatusFact]) -> some View {
        Section(title) {
            if facts.isEmpty {
                Text(filter == .all ? "这一组暂无观察项。" : "这一组没有「\(filter.title)」的项。").foregroundStyle(.secondary)
                    .accessibilityIdentifier("sonori.status.emptyFilter")
            }
            ForEach(facts) { fact in
                SonoriDisclosure(isExpanded: Binding { expandedFacts.contains(fact.id) } set: { open in
                    if open { expandedFacts.insert(fact.id) } else { expandedFacts.remove(fact.id) }
                }) {
                    Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: Theme.Space.md, verticalSpacing: Theme.Space.xs) {
                        detailRow("预期", fact.expected)
                        detailRow("可做", fact.fixHint)
                        detailRow("证据", fact.evidence)
                        detailRow("出现", "\(dashboard.journal.snapshot.records.first(where: { $0.fact == fact })?.seen ?? 0) 次")
                    }
                    .font(Theme.Font.meta).foregroundStyle(.secondary)
                    .padding(Theme.Space.sm).frame(maxWidth: .infinity, alignment: .leading)
                    .background(Color.primary.opacity(Theme.Opacity.hover), in: RoundedRectangle(cornerRadius: Theme.Radius.base, style: .continuous))
                    .padding(.vertical, Theme.Space.xs)
                } label: {
                    HStack(alignment: .firstTextBaseline, spacing: Theme.Space.sm) {
                        Image(systemName: symbol(fact.state)).foregroundStyle(fact.state == .mismatch ? Color.orange : Color.secondary)
                            .frame(width: Theme.Size.icon).accessibilityHidden(true)
                        VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                            Text(fact.title).font(Theme.Font.emphasis)
                            Text(fact.actual).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                        }
                        Spacer(minLength: Theme.Space.sm)
                        Text(label(fact.state)).font(Theme.Font.meta).foregroundStyle(fact.state == .mismatch ? Color.orange : Color.secondary)
                    }
                    .accessibilityElement(children: .combine)
                }
                .accessibilityIdentifier("sonori.status." + fact.id)
            }
        }
    }

    private func detailRow(_ name: String, _ value: String) -> some View {
        GridRow {
            Text(name).fontWeight(.medium).foregroundStyle(.primary)
            Text(value).fixedSize(horizontal: false, vertical: true)
        }
    }

    /// Current value, threshold and breach reason per metric, as text (not color only).
    @ViewBuilder private func healthSection(_ metrics: [HealthMetric]) -> some View {
        Section {
            if dashboard.health.isEmpty {
                Text("尚未采样；启动后立即采样一次，之后每 60 秒一次。").foregroundStyle(.secondary)
            } else if metrics.isEmpty {
                Text("这一组没有「\(filter.title)」的项。").foregroundStyle(.secondary).accessibilityIdentifier("sonori.status.emptyFilter")
            }
            ForEach(metrics) { metric in
                HStack(alignment: .firstTextBaseline, spacing: Theme.Space.sm) {
                    Image(systemName: metric.isBreached ? "exclamationmark.triangle.fill" : "checkmark.circle")
                        .foregroundStyle(metric.isBreached ? Color.orange : Color.secondary)
                        .frame(width: Theme.Size.icon).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: Theme.Space.xxs) {
                        Text(metric.title).font(Theme.Font.emphasis)
                        let detail = [metric.threshold.isEmpty ? nil : "阈值 " + metric.threshold, metric.breach.map { "超限：" + $0 }].compactMap { $0 }
                        if !detail.isEmpty {
                            Text(detail.joined(separator: " · ")).font(Theme.Font.meta)
                                .foregroundStyle(metric.isBreached ? Color.orange : Color.secondary)
                        }
                    }
                    Spacer(minLength: Theme.Space.sm)
                    Text(metric.value).monospacedDigit().multilineTextAlignment(.trailing)
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(metric.spokenText)
                .accessibilityIdentifier("sonori.status.health." + metric.id)
            }
        } header: { Text(StatusSection.health.rawValue) } footer: {
            Text("最近 24 小时的分钟级样本只在内存中保留，不落盘。超限只在这里显示，不出声、不自动重启。")
        }
    }

    private func symbol(_ state: EvidenceState) -> String {
        switch state { case .observed: "eye"; case .mismatch: "exclamationmark.triangle.fill"; case .unknown: "questionmark.circle"; case .disabled: "pause.circle" }
    }
    private func label(_ state: EvidenceState) -> String {
        switch state { case .observed: "已观察"; case .mismatch: "不一致"; case .unknown: "未知"; case .disabled: "已关闭" }
    }
}

/// Pill chips with counts; the picked one carries the accent fill and the selected trait.
private struct StatusFilterChips: View {
    @Binding var selection: StatusFilter
    let count: (StatusFilter) -> Int
    var body: some View {
        HStack(spacing: Theme.Space.xs) {
            Text("显示").foregroundStyle(.secondary).padding(.trailing, Theme.Space.xxs)
            ForEach(StatusFilter.allCases) { filter in
                let picked = selection == filter, n = count(filter)
                Button { selection = filter } label: {
                    HStack(spacing: Theme.Space.xs) {
                        if let symbol = symbol(filter) {
                            Image(systemName: symbol).font(Theme.Font.meta)
                                .foregroundStyle(picked ? Color.accentColor : filter == .unknown ? Color.secondary : Color.orange)
                        }
                        Text(filter.title)
                        Text("\(n)").monospacedDigit().foregroundStyle(picked ? Color.accentColor : Color.secondary)
                    }
                    .padding(.horizontal, Theme.Space.sm + Theme.Space.xxs)
                    .frame(minHeight: Theme.Size.hitMin)
                    .foregroundStyle(picked ? Color.accentColor : Color.primary)
                    .background(Capsule().fill(picked ? Color.accentColor.opacity(Theme.Opacity.selected) : Color.primary.opacity(Theme.Opacity.hover)))
                    .contentShape(Capsule())
                }
                .buttonStyle(.plain)
                .disabled(filter != .all && n == 0)
                .opacity(filter != .all && n == 0 ? Theme.Opacity.disabled : Theme.Opacity.visible)
                .accessibilityLabel("\(filter.title) \(n) 项")
                .accessibilityAddTraits(picked ? .isSelected : [])
                .accessibilityIdentifier("sonori.status.filter." + filter.rawValue)
            }
        }
        .accessibilityElement(children: .contain).accessibilityLabel("按状态筛选")
        .accessibilityIdentifier("sonori.status.summary")
    }
    private func symbol(_ filter: StatusFilter) -> String? {
        switch filter { case .all: nil; case .mismatch, .breach: "exclamationmark.triangle.fill"; case .unknown: "questionmark.circle" }
    }
}

/// A segmented track with a raised pill and per-chain problem counts, which the
/// native segmented picker cannot show. Arrow keys move between chains.
private struct StatusSectionPicker: View {
    @Environment(\.colorScheme) private var colorScheme
    @Binding var selection: StatusSection
    let issues: (StatusSection) -> Int
    var body: some View {
        HStack(spacing: Theme.Space.none) {
            ForEach(StatusSection.allCases) { section in
                let picked = selection == section, n = issues(section)
                Button { selection = section } label: {
                    HStack(spacing: Theme.Space.xs + Theme.Space.xxs) {
                        Text(section.rawValue).fontWeight(picked ? .medium : .regular)
                        if n > 0 {
                            Text("\(n)").font(Theme.Font.meta).monospacedDigit().foregroundStyle(.orange)
                                .padding(.horizontal, Theme.Space.xs + Theme.Space.xxs)
                                .background(Capsule().fill(Color.orange.opacity(Theme.Opacity.selected)))
                        }
                    }
                    .frame(maxWidth: .infinity, minHeight: Theme.Size.hitMin)
                    .background {
                        if picked {
                            // The raised pill sits lighter than the track in both appearances.
                            RoundedRectangle(cornerRadius: Theme.Radius.base, style: .continuous)
                                .fill(colorScheme == .dark ? Color.primary.opacity(Theme.Opacity.selected) : Theme.Surface.card)
                                .shadow(color: .black.opacity(Theme.Opacity.border), radius: 1, y: 0.5)
                        }
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .onMoveCommand { direction in move(direction) }
                .accessibilityLabel(section.rawValue + (n > 0 ? "，\(n) 项需要注意" : ""))
                .accessibilityAddTraits(picked ? .isSelected : [])
                .accessibilityIdentifier("sonori.status.section." + String(describing: section))
            }
        }
        .padding(Theme.Space.xxs)
        .background(Color.primary.opacity(Theme.Opacity.hover), in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
        .accessibilityElement(children: .contain).accessibilityLabel("查看链路")
        .accessibilityIdentifier("sonori.status.section")
    }
    private func move(_ direction: MoveCommandDirection) {
        let all = StatusSection.allCases, index = all.firstIndex(of: selection) ?? 0
        switch direction {
        case .left: selection = all[(index + all.count - 1) % all.count]
        case .right: selection = all[(index + 1) % all.count]
        default: break
        }
    }
}

/// Soft top and bottom edges on the scrolling form instead of a hard cut.
private struct ScrollEdgeFade: View {
    var body: some View {
        VStack(spacing: Theme.Space.none) {
            LinearGradient(colors: [.clear, .black], startPoint: .top, endPoint: .bottom).frame(height: Theme.Space.md)
            Rectangle()
            LinearGradient(colors: [.black, .clear], startPoint: .top, endPoint: .bottom).frame(height: Theme.Space.xxl)
        }
    }
}
