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
        XCTAssertEqual(statuses.map(\.state), [.missing, .missing, .plugin, .missing])
        XCTAssertEqual(statuses.map(\.label), ["未安装 Hook", "未安装 Hook", "未启用", "未安装 Hook"])
        XCTAssertFalse(statuses.contains(where: \.isReady))
        _ = model.setHookInstalled("codex", true)
        statuses = OnboardingHookStatus.scan(model: model)
        XCTAssertEqual(statuses[1].state, .installed)
        XCTAssertTrue(statuses[1].isReady)
        model.setPlatformEnabled("codex", false)
        XCTAssertEqual(OnboardingHookStatus.scan(model: model)[1].label, "Hook 已安装 · 接收已关闭")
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
