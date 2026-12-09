import SwiftUI

struct AnnounceSettingsPane: View {
    let bridge: SonoriBridge
    let announce: AnnounceSettingsSnapshot
    let summaryProvider: SummaryProvider

    var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
            Text("播报规则与时段").font(.system(size: 16, weight: .semibold))
            Text("与 Antigravity 原生体验一致：所有智能体均不播放回合开始音，仅在会话结束或等待你确认时播报项目名与简洁摘要。")
                .font(.system(size: 12))
                .foregroundStyle(.secondary)
            Toggle(
                "会话结束或需确认时播报",
                isOn: Binding(
                    get: { announce.announcesTurnFinish },
                    set: { bridge.send(.setAnnouncesTurnFinish($0)) }
                )
            )
            .accessibilityIdentifier("sonori.settings.announce.turnFinish")
            Toggle(
                "启用免打扰时段（\(announce.quietHoursStart):00 - \(announce.quietHoursEnd):00）",
                isOn: Binding(
                    get: { announce.quietHoursEnabled },
                    set: {
                        bridge.send(.setQuietHours(
                            enabled: $0,
                            startHour: announce.quietHoursStart,
                            endHour: announce.quietHoursEnd
                        ))
                    }
                )
            )
            .accessibilityIdentifier("sonori.settings.quietHours")
            AnnouncePrefixControls(
                bridge: bridge,
                prefixMode: announce.prefixMode,
                customPrefix: announce.customPrefix
            )
            BulletinSettingsSection(
                bridge: bridge,
                settings: announce.bulletin,
                summaryProvider: summaryProvider
            )
        }
    }
}

struct StatusSettingsPane: View {
    let bridge: SonoriBridge
    let status: StatusSettingsSnapshot
    let filteredEvidence: [PlatformEvidenceRowSnapshot]
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            Text("系统状态与诊断").font(.system(size: 16, weight: .semibold))
            HStack(spacing: 12) {
                Text("收件箱保留 \(status.retainedReportsCount) 条")
                Text("会话上限 \(status.maxSessionsLimit)")
                Text("单会话上限 \(status.maxReportsPerSession)")
                Text(status.boundHookPort.map(Self.hookPortText) ?? "本地监听未绑定")
            }
            .font(.system(size: 12, weight: .medium).monospacedDigit())
            if let error = status.lastError, !error.isEmpty {
                HStack(spacing: 8) {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .foregroundStyle(.red)
                        .accessibilityHidden(true)
                    Text(error)
                        .font(.system(size: 12))
                        .foregroundStyle(.red)
                        .textSelection(.enabled)
                        .accessibilityIdentifier("sonori.settings.status.lastError")
                }
                .padding(8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base).fill(CalmNativeTheme.Surface.card(colorScheme)))
            }
            Picker(
                "筛选",
                selection: Binding(get: { status.activeFilter }, set: { bridge.send(.selectStatusFilter($0)) })
            ) {
                ForEach(StatusFilterId.allCases, id: \.self) { f in
                    Text(f.title).tag(f)
                }
            }
            .pickerStyle(.segmented)
            ForEach(filteredEvidence, id: \.platformId) { row in
                HStack {
                    Text(row.platformName).font(.system(size: 12, weight: .semibold))
                    Spacer()
                    Text(row.healthStatus).font(.system(size: 11)).foregroundStyle(.secondary)
                    Text("已收 \(row.receivedReports) 条").font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary)
                }
                .padding(8)
                .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base).fill(CalmNativeTheme.Surface.card(colorScheme)))
            }
        }
    }

    static func hookPortText(_ port: UInt16) -> String {
        "监听端口 127.0.0.1:\(String(port))"
    }
}
