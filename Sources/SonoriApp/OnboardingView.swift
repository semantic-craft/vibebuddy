import SwiftUI
import SonoriCore

struct OnboardingView: View {
    @ObservedObject var model: AppModel
    @ObservedObject var store: InboxStore
    @ObservedObject var flow: OnboardingController
    @ObservedObject var player: PlaybackController
    @Environment(\.dismissWindow) private var dismissWindow
    @Environment(\.openWindow) private var openWindow
    @State private var selectedAgent: AgentIdentity?
    @State private var voiceID = ""
    @State private var auditionRequested = false
    @State private var heard = false
    private var connectedAgents: [AgentProfile] {
        store.snapshot.agents.filter { profile in store.snapshot.connections.contains { $0.identity == profile.id } }
    }
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.lg) {
            Text("开始使用 Sonori").font(Theme.Font.title.bold())
            Text("连接来源 → 选择声音 → 验证新回报").foregroundStyle(.secondary)
            if ProcessInfo.processInfo.arguments.contains("--installation-check") {
                Text("安装验收：来源与凭据隔离，登录项操作会更改真实系统状态。").foregroundStyle(.orange)
            } else if ProcessInfo.processInfo.arguments.contains("--ui-smoke-test") {
                Text("隔离验收：这里只使用示例来源，不代表真实接入成功。").foregroundStyle(.orange)
            }
            switch flow.step {
            case .sources:
                Text("1 · 选择你允许接收的来源").font(Theme.Font.headline)
                Text("先在来源 App 登录并完成一次对话。开启自动发现只列候选，仍需你勾选确认。权限或登录由你在来源 App / 系统设置中处理；Sonori 不收集登录密码。").font(Theme.Font.body)
                SourceSettingsView(model: model, store: store)
                Button("下一步：选择声音") { flow.step = .voice }
                    .disabled(connectedAgents.isEmpty).accessibilityIdentifier(AXID.onboardingNextVoice)
            case .voice:
                Text("2 · 为一个智能体选择并试听声音").font(Theme.Font.headline)
                Picker("智能体", selection: $selectedAgent) {
                    Text("请选择").tag(Optional<AgentIdentity>.none)
                    ForEach(connectedAgents) { Text($0.name).tag(Optional($0.id)) }
                }.onChange(of: selectedAgent) { _, _ in auditionRequested = false; heard = false }
                Picker("系统声音（免 Key）", selection: $voiceID) {
                    Text("请选择声音").tag("")
                    ForEach(PlaybackController.voices, id: \.identifier) { Text("\($0.name) · \($0.language)").tag($0.identifier) }
                }.onChange(of: voiceID) { _, _ in auditionRequested = false; heard = false }
                Text("这里显式选用系统声音。以后可在阵容中选择云端声音；不会借用其他 App 的凭据。").font(Theme.Font.body).foregroundStyle(.secondary)
                HStack {
                    Button("试听所选声音") {
                        guard let profile = selectedProfile else { return }
                        auditionRequested = model.player.preview(profile); heard = false
                    }.disabled(selectedProfile == nil).accessibilityIdentifier(AXID.onboardingPreviewVoice)
                    Button("停止试听") { if model.player.current == nil { model.player.skip() } }
                }
                Text(player.status).font(Theme.Font.body)
                if let profile = selectedProfile, !flow.isCompatible(profile) {
                    Text("所选声音与已有朗读语言不兼容。请选择同语言声音，或先在摘要设置中调整默认朗读语言。").foregroundStyle(.orange)
                }
                Toggle("我已听到所选声音", isOn: $heard).disabled(!auditionRequested)
                Button("使用此声音，等待新回报") {
                    if model.player.current == nil { model.player.skip() }
                    if let profile = selectedProfile { _ = flow.confirmVoice(profile) }
                }.disabled(!heard || selectedProfile.map { !flow.isCompatible($0) } != false).accessibilityIdentifier(AXID.onboardingWaitReport)
                Spacer()
            case .report:
                Text("3 · 在已接入的会话里完成一条新任务").font(Theme.Font.headline)
                Text("首次导入与离线补收保持静默，不算本次新回报。Cursor 需要最后一条 assistant 消息静止 30 秒；其他来源等待可确认的回报。").font(Theme.Font.body)
                if let identity = store.snapshot.onboarding?.agent,
                   let connection = store.snapshot.connections.first(where: { $0.identity == identity }) {
                    Text(model.connectionState(connection).label).font(Theme.Font.body)
                } else { Text("所选来源已断开，请返回重新接入。").foregroundStyle(.orange) }
                if let report = flow.firstNewReport {
                    Label("已收到所选智能体的新回报", systemImage: "checkmark.circle.fill").foregroundStyle(.green)
                    Text(report.title).lineLimit(3)
                    Text("接入已验证；播放状态与接收状态分别记录。普通回报按提示规则响短音。").font(Theme.Font.body)
                    Button("完成并打开阵容") {
                        if flow.finish() { dismissWindow(id: "onboarding"); ShellWindowOpener.open(id: "lineup", using: openWindow) }
                    }.accessibilityIdentifier(AXID.onboardingFinish)
                } else {
                    Label("等待新回报", systemImage: "tray")
                    Text("暂无回报时请检查来源 App 是否已登录、会话是否有新进展、来源开关和文件访问权限；也可稍后继续。").foregroundStyle(.secondary)
                }
                Spacer()
            }
            if !flow.message.isEmpty { Text(flow.message).foregroundStyle(.orange) }
            Divider()
            HStack {
                if flow.step != .sources { Button("返回接入") { flow.step = .sources } }
                Spacer()
                Button("稍后设置") { if flow.deferSetup() { dismissWindow(id: "onboarding") } }
                    .accessibilityIdentifier(AXID.onboardingLater)
            }
        }.font(Theme.Font.body).controlSize(.regular).buttonStyle(RegularButtonStyle()).padding(Theme.Space.xxl).frame(width: Theme.Size.onboardingWidth, height: Theme.Size.settingsHeight)
            .onAppear { flow.begin(); voiceID = PlaybackController.defaultVoice?.voiceID ?? ""; selectedAgent = connectedAgents.first?.id }
            .background(WindowLifecycle())
    }
    private var selectedProfile: AgentProfile? {
        guard var profile = connectedAgents.first(where: { $0.id == selectedAgent }),
              let voice = PlaybackController.voices.first(where: { $0.identifier == voiceID }) else { return nil }
        profile = store.resolvedProfile(profile)
        profile.overridesDefaults = true
        profile.catalogVoice = nil
        profile.voice = VoiceProfile(voiceID: voice.identifier, language: voice.language)
        return profile
    }
}

struct LoginItemSettingsView: View {
    @ObservedObject var controller: LoginItemController
    @Environment(\.scenePhase) private var scenePhase
    @Environment(\.openWindow) private var openWindow
    var body: some View {
        Section {
            Toggle("登录时启动 Sonori", isOn: Binding(get: { controller.state == .enabled || controller.state == .needsApproval }, set: { value in
                Task { await controller.setEnabled(value) }
            })).disabled(controller.busy || (!controller.registrationAllowed && controller.state == .off))
                .accessibilityIdentifier(AXID.loginItemToggle)
            if controller.state == .needsApproval { Button("打开系统登录项设置") { controller.openSettings() } }
            DisclosureGroup("安装与卸载") {
                Button("重新打开安装引导") { ShellWindowOpener.open(id: "onboarding", using: openWindow) }
                    .accessibilityIdentifier(AXID.openOnboarding)
                Button("关闭登录项并退出") {
                    Task { if await controller.prepareForRemoval() { NSApp.terminate(nil) } }
                }.disabled(controller.busy)
            }
        } header: { Text("启动") } footer: {
            Text(ProcessInfo.processInfo.arguments.contains("--installation-check") ? "安装验收：此开关操作真实 macOS 登录项。" : controller.message.isEmpty ? (controller.registrationAllowed ? controller.state.label : "安装到 Applications 后可开启登录项。") : controller.message)
                .lineLimit(1).help(controller.message)
        }
        .onAppear { controller.refresh() }
        .onChange(of: scenePhase) { _, phase in if phase == .active { controller.refresh() } }
    }
}
