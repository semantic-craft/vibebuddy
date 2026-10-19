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
            Text("连接平台 → 选择声音 → 验证新回报").foregroundStyle(.secondary)
            if ProcessInfo.processInfo.arguments.contains("--installation-check") {
                Text("安装验收：来源与凭据隔离，登录项操作会更改真实系统状态。").foregroundStyle(.orange)
            } else if ProcessInfo.processInfo.arguments.contains("--ui-smoke-test") {
                Text("隔离验收：这里只使用示例来源，不代表真实接入成功。").foregroundStyle(.orange)
            }
            switch flow.step {
            case .sources:
                Text("1 · 选择你允许接收的平台").font(Theme.Font.headline)
                Text("先在平台应用中登录并完成一次对话。Codex、Cursor 和 Antigravity 的新会话默认自动接收，可在平台详情中关闭；Grok Bot 和 Yobiru 需首次确认账号。").font(Theme.Font.body)
                sourcePaths
                SourceSettingsView(model: model, store: store)
                Button(connectedAgents.isEmpty ? "暂不接入，先试听声音" : "下一步：选择声音") { flow.step = .voice }
                    .accessibilityIdentifier(AXID.onboardingNextVoice)
            case .voice:
                Text("2 · 为一个说话者选择并试听声音").font(Theme.Font.headline)
                if connectedAgents.isEmpty {
                    Text("还没有接入任何平台。可以先试听系统声音；接入平台后再从「稍后接入平台」回到这里。").foregroundStyle(.secondary)
                        .accessibilityIdentifier(AXID.onboardingNoSources)
                } else {
                    Picker("说话者", selection: $selectedAgent) {
                        Text("请选择").tag(Optional<AgentIdentity>.none)
                        ForEach(connectedAgents) { Text(model.displayName($0)).tag(Optional($0.id)) }
                    }.onChange(of: selectedAgent) { _, _ in auditionRequested = false; heard = false }
                }
                Picker("系统声音（无需密钥）", selection: $voiceID) {
                    Text("请选择声音").tag("")
                    ForEach(model.voiceDirectory.snapshot.systemVoices, id: \.voiceID) { Text("\($0.name) · \($0.language)").tag($0.voiceID) }
                }.onChange(of: voiceID) { _, _ in auditionRequested = false; heard = false }
                Text("系统声音可离线使用，以后可在阵容中选择其他声音。").font(Theme.Font.body).foregroundStyle(.secondary)
                HStack {
                    Button("试听所选声音") {
                        guard let profile = auditionProfile else { return }
                        auditionRequested = model.player.preview(profile); heard = false
                    }.disabled(auditionProfile == nil).accessibilityIdentifier(AXID.onboardingPreviewVoice)
                    Button("停止试听") { if model.player.current == nil { model.player.skip() } }
                }
                Text(player.status).font(Theme.Font.body)
                if let profile = selectedProfile, !flow.isCompatible(profile) {
                    Text("所选声音与已有朗读语言不兼容。请选择同语言声音，或先在通用设置中调整默认朗读语言。").foregroundStyle(.orange)
                }
                Toggle("我已听到所选声音", isOn: $heard).disabled(!auditionRequested)
                if connectedAgents.isEmpty {
                    Button("稍后接入平台") {
                        if model.player.current == nil { model.player.skip() }
                        if flow.deferSetup() { dismissWindow(id: "onboarding") }
                    }.accessibilityIdentifier(AXID.onboardingDeferSources)
                } else {
                Button("使用此声音，等待新回报") {
                    if model.player.current == nil { model.player.skip() }
                    if let profile = selectedProfile { _ = flow.confirmVoice(profile) }
                }.disabled(!heard || selectedProfile.map { !flow.isCompatible($0) } != false).accessibilityIdentifier(AXID.onboardingWaitReport)
                }
                Spacer()
            case .report:
                Text("3 · 在已接入的会话里完成一条新任务").font(Theme.Font.headline)
                Text("首次导入与离线补收保持静默，不算本次新回报。Cursor 会在最后一条回复保持不变 30 秒后接收；其他平台等待任务完成。").font(Theme.Font.body)
                if let identity = store.snapshot.onboarding?.agent,
                   let connection = store.snapshot.connections.first(where: { $0.identity == identity }) {
                    Text(model.connectionState(connection).label).font(Theme.Font.body)
                } else { Text("所选平台已断开，请返回重新接入。").foregroundStyle(.orange) }
                if let report = flow.firstNewReport {
                    Label("已收到所选说话者的新回报", systemImage: "checkmark.circle.fill").foregroundStyle(.green)
                    Text(report.title).lineLimit(3)
                    Text("接入已验证；播放状态与接收状态分别记录。普通回报按提示规则播放提示音。").font(Theme.Font.body)
                    Button("完成并打开阵容") {
                        if flow.finish() { dismissWindow(id: "onboarding"); ShellWindowOpener.open(id: "lineup", using: openWindow) }
                    }.accessibilityIdentifier(AXID.onboardingFinish)
                } else {
                    Label("等待新回报", systemImage: "tray")
                    Text("暂无回报时请检查平台应用 是否已登录、会话是否有新进展、平台开关和文件访问权限；也可稍后继续。").foregroundStyle(.secondary)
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
        }.font(Theme.Font.body).controlSize(.regular).modifier(AccessibleMotion()).buttonStyle(RegularButtonStyle()).padding(Theme.Space.xxl).frame(width: Theme.Size.onboardingWidth, height: Theme.Size.settingsHeight)
            .onAppear { flow.begin(); voiceID = PlaybackController.defaultVoice?.voiceID ?? ""; selectedAgent = connectedAgents.first?.id }
            .background(WindowLifecycle())
    }
    private var sourcePaths: some View {
        let counts = Dictionary(grouping: store.snapshot.connections.map(\.kind) + model.candidates.map(\.identity.source), by: { $0 }).mapValues(\.count)
        return VStack(alignment: .leading, spacing: Theme.Space.xs) {
            ForEach(OnboardingSourceStatus.scan(roots: model.sourceRoots, sessionCounts: counts)) { status in
                HStack(alignment: .firstTextBaseline) {
                    Image(systemName: status.isDetected ? "checkmark.circle.fill" : "circle.dashed")
                        .foregroundStyle(status.isDetected ? .green : .secondary).accessibilityHidden(true)
                    Text(status.kind.platform.name).frame(width: Theme.Size.onboardingSourceLabel, alignment: .leading)
                    Text(status.path).font(Theme.Font.meta.monospaced()).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle).textSelection(.enabled)
                    Spacer()
                    Text(status.label).font(Theme.Font.meta).foregroundStyle(status.isDetected ? .primary : .secondary)
                }.accessibilityElement(children: .combine).accessibilityIdentifier(AXID.child(AXID.onboardingSourcePath, status.id))
            }
        }
    }
    /// Audition works before any platform is connected, using a neutral speaker.
    private var auditionProfile: AgentProfile? {
        if let selectedProfile { return selectedProfile }
        guard connectedAgents.isEmpty, let voice = model.voiceDirectory.snapshot.systemVoices.first(where: { $0.voiceID == voiceID }) else { return nil }
        return AgentProfile(id: OnboardingSourceStatus.previewIdentity, name: "Sonori", voice: VoiceProfile(voiceID: voice.voiceID, language: voice.language))
    }
    private var selectedProfile: AgentProfile? {
        guard var profile = connectedAgents.first(where: { $0.id == selectedAgent }),
              let voice = model.voiceDirectory.snapshot.systemVoices.first(where: { $0.voiceID == voiceID }) else { return nil }
        profile = store.resolvedProfile(profile)
        profile.overridesDefaults = true
        profile.catalogVoice = nil
        profile.voice = VoiceProfile(voiceID: voice.voiceID, language: voice.language)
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
            SonoriDisclosure("安装与卸载") {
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
