import XCTest
import AVFoundation
import SonoriCore
@testable import SonoriApp

@MainActor private final class FakeLoginItem: LoginItemService {
    var state: LoginItemState = .off
    var requiresApproval = false
    var rejectsRemoval = false
    var requests: [Bool] = []
    func setEnabled(_ enabled: Bool) async throws {
        requests.append(enabled)
        if !enabled && rejectsRemoval { throw CocoaError(.fileWriteNoPermission) }
        state = enabled ? (requiresApproval ? .needsApproval : .enabled) : .off
    }
    func openSettings() {}
}

@MainActor final class OnboardingTests: XCTestCase {
    func testPlatformVoiceCanBeSavedBeforeAnyReportAndOnlyCompletionVerifies() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let url = root.appendingPathComponent("state.json")
        let store = try InboxStore(url: url)
        let directory = VoiceDirectory(enumerate: { [.init(binding: .init(provider: "system", voiceID: "fixture", name: "Fixture", language: "zh-CN"))] })
        let flow = OnboardingController(store: store, voiceDirectory: directory)
        XCTAssertTrue(flow.confirmPlatformVoice(.init(voiceID: "fixture", language: "zh-CN"), source: "antigravity"))
        XCTAssertTrue(store.snapshot.agents.isEmpty)
        XCTAssertEqual(store.snapshot.sourcePreferences?.defaults?["antigravity"]?.voice?.voiceID, "fixture")
        XCTAssertEqual(store.snapshot.sourcePreferences?.defaults?["antigravity"]?.milestoneRule?.announcement, .all)
        let resumedStore = try InboxStore(url: url)
        let resumed = OnboardingController(store: resumedStore, voiceDirectory: directory)
        resumed.begin(); XCTAssertEqual(resumed.step, .report)
        let id = AgentIdentity(source: "antigravity", accountScope: "fixture", stableAgentID: "new-session")
        var start = Report(nativeID: "start", agent: id, text: "开始", occurredAt: .now)
        start.phase = .started; start.isLiveReceipt = true
        try resumedStore.update { $0.reports.append(start) }
        XCTAssertNil(resumed.firstNewReport)
        var other = Report(nativeID: "other", agent: .platformSpeaker("codex"), text: "别的平台", occurredAt: .now)
        other.isLiveReceipt = true
        try resumedStore.update { $0.reports.append(other) }
        XCTAssertFalse(resumed.finish())
        var finish = Report(nativeID: "finish", agent: id, text: "Sonori 接入测试完成。", occurredAt: .now)
        finish.isLiveReceipt = true; finish.playback = .failed
        try resumedStore.update { $0.reports.append(finish) }
        XCTAssertEqual(resumed.firstNewReport?.playback, .failed, "Reception must not claim successful playback")
        XCTAssertTrue(resumed.finish())
    }

    func testProjectWizardRecognizesItsSessionReport() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("state.json"))
        let sessionID = AgentIdentity(source: "antigravity", accountScope: "fixture", stableAgentID: "session")
        var session = AgentProfile(id: sessionID, name: "Task", voice: .init(voiceID: "fixture", language: "zh-CN"))
        session.project = "path:/fixture/project"
        try store.save(session)
        let projectID = AgentIdentity.projectSpeaker("antigravity", project: "path:/fixture/project")
        var speaker = AgentProfile(id: projectID, name: "Project", voice: session.voice)
        speaker.overridesDefaults = true
        try store.save(speaker)
        let flow = OnboardingController(store: store, voiceDirectory: VoiceDirectory(enumerate: { [.init(binding: .init(provider: "system", voiceID: "fixture", name: "Fixture", language: "zh-CN"))] }))
        XCTAssertTrue(flow.confirmVoice(speaker))
        var report = Report(nativeID: "new", agent: sessionID, text: "测试完成", occurredAt: .now)
        report.isLiveReceipt = true
        try store.update { $0.reports.append(report) }
        XCTAssertEqual(flow.firstNewReport?.text, "测试完成")
    }
    func testApprovalAndUninstallReadBackSystemState() async {
        let service = FakeLoginItem(); service.requiresApproval = true
        let controller = LoginItemController(service: service, registrationAllowed: true)
        let enabled = await controller.setEnabled(true)
        XCTAssertFalse(enabled); XCTAssertEqual(controller.state, .needsApproval)
        service.state = .enabled; controller.refresh()
        XCTAssertEqual(controller.state, .enabled)
        XCTAssertTrue(controller.message.isEmpty, "External system changes must clear stale approval text")
        service.rejectsRemoval = true
        let rejected = await controller.prepareForRemoval()
        XCTAssertFalse(rejected); XCTAssertEqual(controller.state, .enabled)
        XCTAssertFalse(controller.message.isEmpty, "Failed removal must retain its error message")
        service.rejectsRemoval = false
        let removed = await controller.prepareForRemoval()
        XCTAssertTrue(removed); XCTAssertEqual(controller.state, .off)
        XCTAssertEqual(service.requests, [true, false, false])
    }
    func testDevelopmentBundleCannotRegisterButCanRemoveExistingItem() async {
        let service = FakeLoginItem()
        let controller = LoginItemController(service: service, registrationAllowed: false)
        let result = await controller.setEnabled(true)
        XCTAssertFalse(result); XCTAssertTrue(service.requests.isEmpty)
        service.state = .enabled
        let removed = await controller.prepareForRemoval()
        XCTAssertTrue(removed); XCTAssertEqual(service.requests, [false])
    }
    func testFirstRunPersistsAndOnlySelectedLiveReportCompletes() async throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        let flow = OnboardingController(store: store, voiceDirectory: VoiceDirectory(enumerate: { [.init(binding: .init(provider: "system", voiceID: "fixture", name: "Fixture", language: "en"))] }))
        XCTAssertTrue(flow.claimAutomaticPresentation()); XCTAssertFalse(flow.claimAutomaticPresentation())
        flow.begin()
        let identity = AgentIdentity(source: "fixture", accountScope: "local", stableAgentID: "selected")
        let profile = AgentProfile(id: identity, name: "Fixture", voice: .init(voiceID: "fixture", language: "en"))
        try store.save(profile)
        try store.receive(.init(nativeID: "before", agent: identity, text: "already received", occurredAt: .now), historical: false)
        XCTAssertTrue(flow.confirmVoice(profile)); XCTAssertNil(flow.firstNewReport)
        try store.receive(.init(nativeID: "history", agent: identity, text: "old imported report", occurredAt: .now), historical: true)
        XCTAssertNil(flow.firstNewReport); XCTAssertFalse(flow.finish())
        let other = AgentIdentity(source: "fixture", accountScope: "local", stableAgentID: "other")
        try store.save(AgentProfile(id: other, name: "Other", voice: profile.voice))
        try store.receive(.init(nativeID: "other-live", agent: other, text: "other", occurredAt: .now), historical: false)
        XCTAssertNil(flow.firstNewReport)
        let reloaded = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        let resumed = OnboardingController(store: reloaded); resumed.begin()
        XCTAssertEqual(resumed.step, .report); XCTAssertNil(resumed.firstNewReport)
        try reloaded.receive(.init(nativeID: "new", agent: identity, text: "new selected report", occurredAt: .now), historical: false)
        XCTAssertEqual(resumed.firstNewReport?.text, "new selected report")
        XCTAssertTrue(resumed.finish()); XCTAssertFalse(reloaded.snapshot.shouldOfferOnboarding)
    }
    func testRejectedBusyPreviewIsNotAcceptedAsSelectedAudition() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let voice = try XCTUnwrap(PlaybackController.voices.first)
        let profile = AgentProfile(id: .init(source: "fixture", accountScope: "local", stableAgentID: "a"), name: "Fixture", voice: .init(voiceID: voice.identifier, language: voice.language))
        let player = PlaybackController(store: store, synthesizer: StubSpeechSynthesizer(), services: VoiceServices(credentials: MemoryVoiceCredentials()))
        XCTAssertTrue(player.preview(profile))
        XCTAssertFalse(player.preview(profile), "A refused request must not authorize the wizard's confirmation")
        player.skip()
        var unavailable = profile; unavailable.voice.voiceID = "missing-system-voice"
        XCTAssertFalse(player.preview(unavailable))
    }
    func testRejectsVoiceConflictingWithSavedReadingLanguage() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let identity = AgentIdentity(source: "fixture", accountScope: "local", stableAgentID: "a")
        let profile = AgentProfile(id: identity, name: "Fixture", voice: .init(voiceID: "fixture-en", language: "en"))
        try store.save(profile)
        try store.update {
            var reading = ReadingSettings(); reading.language = .ja; $0.milestoneReading = reading
        }
        let flow = OnboardingController(store: store)
        XCTAssertFalse(flow.confirmVoice(profile))
        XCTAssertNil(store.snapshot.onboarding?.agent)
    }
    func testExistingUsersAndDeferredSetupDoNotGetForcedWizard() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let flow = OnboardingController(store: store)
        XCTAssertTrue(flow.deferSetup()); XCTAssertFalse(store.snapshot.shouldOfferOnboarding)
        let reopened = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        XCTAssertFalse(reopened.snapshot.shouldOfferOnboarding)
        var old = InboxSnapshot()
        old.agents = [AgentProfile(id: .init(source: "codex", accountScope: "local", stableAgentID: "existing"), name: "Existing", voice: store.defaultVoice)]
        XCTAssertFalse(old.shouldOfferOnboarding)
    }
}

final class OnboardingSourceStatusTests: XCTestCase {
    @MainActor func testListsEveryPlatformWithHookState() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("sonori-onboard-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: home) }
        let store = try InboxStore(url: home.appendingPathComponent("inbox.json"))
        let model = AppModel(store: store, housekeeping: false, sourceRoots: SourceRoots(home: home.appendingPathComponent("home"), localScope: "local:test"))
        var statuses = OnboardingHookStatus.scan(model: model)
        XCTAssertEqual(statuses.map(\.platform.id), Platform.all.map(\.id))
        for status in statuses {
            switch status.id {
            case "cindy": XCTAssertEqual(status.state, .pluginWaiting); XCTAssertEqual(status.label, "未启用")
            case "claude-code", "codex", "antigravity", "grok-build", "zcode":
                XCTAssertEqual(status.state, .missing); XCTAssertEqual(status.label, "未安装 Hook")
            default: XCTAssertEqual(status.state, .listener); XCTAssertEqual(status.label, "未启用")
            }
        }
        XCTAssertFalse(statuses.contains(where: \.isReady))
        model.setPlatformEnabled("cindy", true)
        let cindy = try XCTUnwrap(OnboardingHookStatus.scan(model: model).first { $0.id == "cindy" })
        XCTAssertEqual(cindy.state, .pluginWaiting)
        XCTAssertEqual(cindy.label, "等待 Cindy 回报")
        XCTAssertEqual(cindy.connectionHint, "在 Cindy 导入 Sonori 插件")
        XCTAssertFalse(cindy.isReady)
        _ = model.setHookInstalled("codex", true)
        statuses = OnboardingHookStatus.scan(model: model)
        let codex = try XCTUnwrap(statuses.first { $0.id == "codex" })
        XCTAssertEqual(codex.state, .installed)
        XCTAssertTrue(codex.isReady)
        model.setPlatformEnabled("codex", false)
        XCTAssertEqual(OnboardingHookStatus.scan(model: model).first { $0.id == "codex" }?.label, "Hook 已安装 · 接收已关闭")
    }

    @MainActor func testNoSourceUserCanAuditionSystemVoiceAndDefer() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        guard let voice = AVSpeechSynthesisVoice.speechVoices().first else { throw XCTSkip("No system voice") }
        let speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, services: VoiceServices(credentials: MemoryVoiceCredentials()))
        let profile = AgentProfile(id: OnboardingHookStatus.previewIdentity, name: "Sonori", voice: VoiceProfile(voiceID: voice.identifier, language: voice.language))
        XCTAssertTrue(player.preview(profile))
        XCTAssertEqual(speech.submitted.count, 1)
        XCTAssertTrue(store.snapshot.agents.isEmpty, "Audition must not create a speaker")
        let flow = OnboardingController(store: store)
        flow.begin()
        XCTAssertTrue(flow.deferSetup())
        XCTAssertEqual(store.snapshot.onboarding?.deferred, true)
    }
}
