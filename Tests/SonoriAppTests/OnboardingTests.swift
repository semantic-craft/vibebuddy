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
        XCTAssertFalse(flow.confirmVoice(profile), "An unconfirmed source must not qualify")
        try store.update { $0.connections.append(.init(path: "fixture", scope: "local", sessionID: "selected", source: "fixture")) }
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
            $0.connections.append(.init(path: "fixture", scope: "local", sessionID: "a", source: "fixture"))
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
        old.connections = [.init(path: "fixture", scope: "local", sessionID: "existing")]
        XCTAssertFalse(old.shouldOfferOnboarding)
    }
}

final class OnboardingSourceStatusTests: XCTestCase {
    func testListsEveryPlatformPathWithDetectionState() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent("sonori-onboard-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: home) }
        let roots = SourceRoots(home: home, localScope: "local:test")
        try FileManager.default.createDirectory(at: roots.directory(.codex), withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: roots.directory(.cursor), withIntermediateDirectories: true)
        let statuses = OnboardingSourceStatus.scan(roots: roots, sessionCounts: ["cursor": 3])
        XCTAssertEqual(statuses.map(\.kind), SourceKind.allCases)
        let byKind = Dictionary(uniqueKeysWithValues: statuses.map { ($0.kind, $0) })
        XCTAssertEqual(byKind[.codex]?.state, .empty)
        XCTAssertEqual(byKind[.codex]?.label, "未检测到会话")
        XCTAssertEqual(byKind[.codex]?.path, "~/.codex/sessions")
        XCTAssertEqual(byKind[.cursor]?.state, .detected(3))
        XCTAssertEqual(byKind[.antigravity]?.state, .missing)
        XCTAssertTrue(byKind[.antigravity]?.label.hasPrefix("未检测到会话") == true)
        XCTAssertEqual(byKind[.grokBuild]?.path, "~/.grok/sessions")
    }

    @MainActor func testNoSourceUserCanAuditionSystemVoiceAndDefer() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = try InboxStore(url: directory.appendingPathComponent("inbox.json"))
        guard let voice = AVSpeechSynthesisVoice.speechVoices().first else { throw XCTSkip("No system voice") }
        let speech = StubSpeechSynthesizer()
        let player = PlaybackController(store: store, synthesizer: speech, services: VoiceServices(credentials: MemoryVoiceCredentials()))
        let profile = AgentProfile(id: OnboardingSourceStatus.previewIdentity, name: "Sonori", voice: VoiceProfile(voiceID: voice.identifier, language: voice.language))
        XCTAssertTrue(store.snapshot.connections.isEmpty)
        XCTAssertTrue(player.preview(profile))
        XCTAssertEqual(speech.submitted.count, 1)
        XCTAssertTrue(store.snapshot.agents.isEmpty, "Audition must not create a speaker")
        let flow = OnboardingController(store: store)
        flow.begin()
        XCTAssertTrue(flow.deferSetup())
        XCTAssertEqual(store.snapshot.onboarding?.deferred, true)
    }
}
