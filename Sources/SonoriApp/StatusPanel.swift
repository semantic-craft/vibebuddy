import SwiftUI
import SonoriCore

struct StatusPanel: View {
    @ObservedObject var dashboard: StatusDashboard
    @State private var section = "本机与保活"
    @State private var darkPreview = false
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            HStack {
                VStack(alignment: .leading, spacing: Theme.Space.xs) {
                    Text("听觉工作链路").font(Theme.Font.title)
                    Text(dashboard.isolated ? "隔离预览 · 全部为合成数据" : "本机观察 · 未知与不一致分别呈现")
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Button("导出台账") { dashboard.exportMarkdown() }.accessibilityIdentifier("sonori.status.export")
            }
            HStack(spacing: Theme.Space.lg) {
                Label("\(dashboard.facts.filter { $0.state == .mismatch }.count) 项不一致", systemImage: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                Label("\(dashboard.facts.filter { $0.state == .unknown }.count) 项未知", systemImage: "questionmark.circle").foregroundStyle(.secondary)
                Label(healthSummary, systemImage: breachedHealth.isEmpty ? "heart.text.square" : "exclamationmark.triangle.fill")
                    .foregroundStyle(breachedHealth.isEmpty ? Color.secondary : Color.orange)
                    .accessibilityIdentifier("sonori.status.health.summary")
            }
            Picker("查看链路", selection: $section) {
                Text("本机与保活").tag("本机与保活")
                Text("接收与桥接").tag("接收与桥接")
                Text("模型与执行").tag("模型与执行")
                Text("运行健康").tag("运行健康")
            }.pickerStyle(.segmented).accessibilityIdentifier("sonori.status.section")
            ScrollView {
                VStack(alignment: .leading, spacing: Theme.Space.md) {
                    if section == "本机与保活" {
                        GroupBox {
                            VStack(alignment: .leading, spacing: Theme.Space.sm) {
                                Toggle("任务期间保持 Mac 清醒", isOn: $dashboard.keepAwake).accessibilityIdentifier("sonori.status.awake")
                                Toggle("我确认还有外部任务运行", isOn: $dashboard.manualTaskActive).disabled(!dashboard.keepAwake)
                                Text("本地待播／播报或手动确认的任务结束约 2 分钟后释放。允许屏幕休眠，不接管 Amphetamine。")
                                    .font(Theme.Font.meta).foregroundStyle(.secondary)
                            }.frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                    if section == "运行健康" { healthSection }
                    ForEach(dashboard.facts.filter { $0.section == section }) { fact in
                        GroupBox {
                            SonoriDisclosure {
                                VStack(alignment: .leading, spacing: Theme.Space.xs) {
                                    Text("预期：" + fact.expected)
                                    Text("可做：" + fact.fixHint)
                                    Text("证据：" + fact.evidence)
                                    Text("Seen \(dashboard.journal.snapshot.records.first(where: { $0.fact == fact })?.seen ?? 0)× · 已记录的状态出现次数")
                                }.font(Theme.Font.meta).foregroundStyle(.secondary).padding(.top, Theme.Space.sm)
                            } label: {
                                HStack(alignment: .top, spacing: Theme.Space.sm) {
                                    Image(systemName: symbol(fact.state)).foregroundStyle(fact.state == .mismatch ? Color.orange : Color.secondary)
                                    VStack(alignment: .leading, spacing: Theme.Space.xs) {
                                        HStack { Text(fact.title).font(Theme.Font.emphasis); Spacer(); Text(label(fact.state)).font(Theme.Font.meta).foregroundStyle(.secondary) }
                                        Text(fact.actual).fixedSize(horizontal: false, vertical: true)
                                    }
                                }
                            }.accessibilityIdentifier("sonori.status." + fact.id)
                        }
                    }
                }.padding(.trailing, Theme.Space.xs)
            }
            Divider()
            Toggle("状态变化提示音", isOn: $dashboard.soundEnabled).accessibilityIdentifier("sonori.status.sound")
            Toggle("只读本机 Yobiru 与 Magpie 配置", isOn: $dashboard.readConfiguration).accessibilityIdentifier("sonori.status.config")
            Text("变化稳定 5 秒后记录；提示最多每分钟一次，勿扰及播报中静音。JSON 仅变化时写，台账不自动改 LESSONS。")
                .font(Theme.Font.meta).foregroundStyle(.secondary)
            if let error = dashboard.error { Text(error).foregroundStyle(.orange) }
            if dashboard.isolated {
                HStack {
                    Toggle("深色隔离外观", isOn: $darkPreview).onChange(of: darkPreview) { _, dark in NSApp.appearance = NSAppearance(named: dark ? .darkAqua : .aqua) }
                }
            }
        }.padding(Theme.Space.lg).font(Theme.Font.body)
            .onAppear { dashboard.panelAppeared() }
            .onDisappear { dashboard.panelDisappeared() }
    }
    private var breachedHealth: [HealthMetric] { dashboard.health.filter(\.isBreached) }
    private var healthSummary: String {
        dashboard.health.isEmpty ? "运行健康：尚未采样" : breachedHealth.isEmpty ? "运行健康：正常" : "运行健康：\(breachedHealth.count) 项超限"
    }
    /// Current value, threshold and breach reason per metric, as text (not color only).
    @ViewBuilder private var healthSection: some View {
        GroupBox {
            VStack(alignment: .leading, spacing: Theme.Space.sm) {
                if dashboard.health.isEmpty {
                    Text("尚未采样；启动后立即采样一次，之后每 60 秒一次。")
                }
                ForEach(dashboard.health) { metric in
                    HStack(alignment: .top, spacing: Theme.Space.sm) {
                        Image(systemName: metric.isBreached ? "exclamationmark.triangle.fill" : "checkmark.circle")
                            .foregroundStyle(metric.isBreached ? Color.orange : Color.secondary)
                            .accessibilityHidden(true)
                        VStack(alignment: .leading, spacing: Theme.Space.xs) {
                            HStack {
                                Text(metric.title).font(Theme.Font.emphasis)
                                Spacer()
                                Text(metric.value)
                            }
                            if !metric.threshold.isEmpty {
                                Text("阈值 " + metric.threshold).font(Theme.Font.meta).foregroundStyle(.secondary)
                            }
                            if let breach = metric.breach {
                                Text("超限：" + breach).font(Theme.Font.meta).foregroundStyle(.orange)
                            }
                        }
                    }
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(metric.spokenText)
                    .accessibilityIdentifier("sonori.status.health." + metric.id)
                }
                Text("最近 24 小时的分钟级样本只在内存中保留，不落盘。超限只在这里显示，不出声、不自动重启。")
                    .font(Theme.Font.meta).foregroundStyle(.secondary)
            }.frame(maxWidth: .infinity, alignment: .leading)
        }
    }
    private func symbol(_ state: EvidenceState) -> String {
        switch state { case .observed: "eye"; case .mismatch: "exclamationmark.triangle.fill"; case .unknown: "questionmark.circle"; case .disabled: "pause.circle" }
    }
    private func label(_ state: EvidenceState) -> String {
        switch state { case .observed: "已观察"; case .mismatch: "不一致"; case .unknown: "未知"; case .disabled: "已关闭" }
    }
}
