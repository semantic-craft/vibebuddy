import SwiftUI
import SonoriCore

struct ZCodeQuotaSettings: View {
    @ObservedObject var monitor: QuotaMonitor
    @State private var useClient = true
    @State private var key = ""
    @State private var region = ZCodeQuotaRegion.bigmodel
    var body: some View {
        Section {
            Picker("区域", selection: $region) {
                ForEach(ZCodeQuotaRegion.allCases, id: \.self) { Text($0.label).tag($0) }
            }
            Picker("凭据来源", selection: $useClient) {
                Text("ZCode 登录（优先）").tag(true)
                Text("手动输入").tag(false)
            }
            if !useClient {
                SecureField("Coding Plan API Key", text: $key)
                    .accessibilityIdentifier("sonori.zcode.quota.key")
            }
            HStack {
                if useClient {
                    Button("连接客户端额度") { monitor.connectZCodeClient(region: region) }
                } else {
                    Button("使用已保存密钥") { monitor.useSavedZCodeKey(region: region) }
                    Button("保存并刷新") { Task { await monitor.configureZCode(region: region, key: key); key = "" } }
                        .disabled(key.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
                Button("刷新额度") { monitor.refreshZCode() }.disabled(!monitor.zcodeConfigured || monitor.zcodeRefreshing)
                Button("断开额度") { Task { await monitor.disconnectZCode() } }.disabled(!monitor.zcodeConfigured)
            }
            .disabled(monitor.zcodeMutating)
            Text(monitor.zcodeStatus).font(Theme.Font.body).foregroundStyle(.secondary)
            ForEach(monitor.zcodeReadings, id: \.key) { reading in
                LabeledContent(reading.account.hasSuffix(":5h") ? "5 小时剩余" : "本周剩余") {
                    Text(reading.remainingPct.map { String(format: "%.1f%%", $0) } ?? "未知").monospacedDigit()
                }
                if let reset = reading.resetsAt { LabeledContent("重置时间", value: reset.formatted(date: .abbreviated, time: .shortened)) }
            }
        } header: { Text("Coding Plan 额度") } footer: {
            Text("单独连接额度服务，每 5 分钟刷新。5 小时或周额度低于 10% 时提醒一次；勿扰时不出声。优先复用客户端个人 Coding Plan 登录；短期令牌不落盘。登录不可用时可切换手动输入。手动输入的密钥保存在 Sonori 钥匙串。")
        }.onAppear { region = monitor.zcodeRegion; useClient = !monitor.zcodeConfigured || monitor.zcodeUsesClient }
    }
}
