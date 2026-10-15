import XCTest
import AVFoundation
import AppKit
import Combine
import SonoriCore
@testable import SonoriApp

@MainActor final class VoiceDirectoryTests: XCTestCase {
    func testConsumersShareOneEnumerationWhileSnapshotIsValid() {
        var enumerations = 0
        let voice = LineupVoice(provider: "system", voiceID: "ja-female", name: "Fixture", language: "ja-JP")
        let directory = VoiceDirectory(enumerate: {
            enumerations += 1
            return [.init(binding: voice, isFemale: true)]
        })
        XCTAssertEqual(enumerations, 0, "Construction must not enumerate before a consumer needs the directory")
        for _ in 0..<20 {
            XCTAssertEqual(directory.snapshot.systemVoices, [voice])
            XCTAssertEqual(directory.snapshot.entries.filter(\.previewable).map(\.binding), [voice])
            XCTAssertEqual(directory.snapshot.presets.first { $0.0 == "日语女声组（系统）" }?.1, [voice])
        }
        XCTAssertEqual(enumerations, 1, "Re-rendering and opening another consumer must reuse the effective snapshot")
    }
    func testSavingAnOldSelectionRejectsRemovedVoiceEvenBeforeNotification() throws {
        let old = LineupVoice(provider: "system", voiceID: "old", name: "Old", language: "ja-JP")
        let new = LineupVoice(provider: "system", voiceID: "new", name: "New", language: "ja-JP")
        var installed = [VoiceDirectory.SystemVoice(binding: old)]
        let directory = VoiceDirectory(enumerate: { installed })
        let selection = try XCTUnwrap(directory.snapshot.systemVoices.first)
        installed = [.init(binding: new)]
        XCTAssertThrowsError(try directory.ensureAvailable([selection]))
        XCTAssertEqual(directory.snapshot.systemVoices, [new], "A save-time refresh must also update other consumers")
        XCTAssertNoThrow(try directory.ensureAvailable([new]))
        let multilingual = LineupVoice(provider: "grok", voiceID: "ara", name: "Ara", language: "ja-JP")
        XCTAssertNoThrow(try directory.ensureAvailable([multilingual]), "System availability must not reinterpret provider languages")
        XCTAssertEqual(multilingual.language, "ja-JP")
    }
    func testDirectoryChangeAndForegroundInvalidateOnceForAllPages() async {
        let center = NotificationCenter()
        var calls = 0
        var installed = [VoiceDirectory.SystemVoice(binding: .init(provider: "system", voiceID: "old", name: "Old", language: "en-US"))]
        let directory = VoiceDirectory(notifications: center, enumerate: { calls += 1; return installed })
        XCTAssertEqual(directory.snapshot.systemVoices.first?.voiceID, "old")
        for event in [AVSpeechSynthesizer.availableVoicesDidChangeNotification, NSApplication.didBecomeActiveNotification] {
            installed = [.init(binding: .init(provider: "system", voiceID: event.rawValue, name: "New", language: "en-US"))]
            let changed = expectation(description: "visible consumers are invalidated")
            let observation = directory.objectWillChange.sink { changed.fulfill() }
            center.post(name: event, object: nil)
            await fulfillment(of: [changed], timeout: 1)
            observation.cancel()
            let beforeRead = calls
            for _ in 0..<5 { XCTAssertEqual(directory.snapshot.systemVoices.first?.voiceID, event.rawValue) }
            XCTAssertEqual(calls, beforeRead + 1)
        }
        XCTAssertEqual(calls, 3)
    }
    func testOnboardingDoesNotSaveRemovedSelectionAndCanSaveReplacement() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let old = LineupVoice(provider: "system", voiceID: "old", name: "Old", language: "en-US")
        let new = LineupVoice(provider: "system", voiceID: "new", name: "New", language: "en-US")
        var installed = [VoiceDirectory.SystemVoice(binding: old)]
        let directory = VoiceDirectory(enumerate: { installed })
        let flow = OnboardingController(store: store, voiceDirectory: directory)
        let identity = AgentIdentity(source: "fixture", accountScope: "local", stableAgentID: "speaker")
        var profile = AgentProfile(id: identity, name: "Fixture", voice: .init(voiceID: "old", language: "en-US"))
        profile.overridesDefaults = true
        try store.save(profile)
        try store.update { $0.connections = [.init(path: "fixture", scope: "local", sessionID: "speaker", source: "fixture")] }
        XCTAssertEqual(directory.snapshot.systemVoices, [old])
        installed = [.init(binding: new)]
        XCTAssertFalse(flow.confirmVoice(profile))
        XCTAssertNil(store.snapshot.onboarding?.agent)
        XCTAssertEqual(store.snapshot.agents.first?.voice.voiceID, "old")
        profile.voice.voiceID = "new"
        XCTAssertTrue(flow.confirmVoice(profile))
        XCTAssertEqual(store.snapshot.agents.first?.voice.voiceID, "new")
        XCTAssertEqual(flow.step, .report)
    }
    func testNewSourceAssignmentUsesTheSharedRefreshedDirectory() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        var enumerations = 0
        var installed = [VoiceDirectory.SystemVoice(binding: .init(provider: "system", voiceID: "second", name: "Second", language: "en-US"))]
        let directory = VoiceDirectory(enumerate: { enumerations += 1; return installed })
        let identity = AgentIdentity(source: "grok-bot-cache", accountScope: "fixture", stableAgentID: "new-bot")
        let model = AppModel(store: store, startMonitoring: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()), voiceDirectory: directory,
            sourceRoots: SourceRoots(home: root), sourceAttach: { _, _, _, _, _ in CodexBatch(identity: identity, reports: []) })
        var defaults = PlatformDefaults(); defaults.voice = .init(voiceID: "first", language: "en-US"); defaults.automaticallySeparateVoices = true
        try store.update { var prefs = SourcePreferences(); prefs.defaults = ["grok-bot-cache": defaults]; $0.sourcePreferences = prefs }
        try store.save(AgentProfile(id: .init(source: "grok-bot-cache", accountScope: "fixture", stableAgentID: "existing"), name: "Existing", voice: defaults.voice!))
        XCTAssertEqual(model.voiceDirectory.snapshot.systemVoices.first?.voiceID, "second")
        installed = [.init(binding: .init(provider: "system", voiceID: "replacement", name: "Replacement", language: "en-US"))]
        directory.invalidate()
        await model.attach(root.appendingPathComponent("fixture.json"), source: "grok-bot-cache", expectedIdentity: identity)
        let added = try XCTUnwrap(store.snapshot.agents.first { $0.id == identity })
        XCTAssertEqual(added.automaticVoice?.voiceID, "replacement")
        XCTAssertEqual(enumerations, 2)
        XCTAssertEqual(model.voiceDirectory.snapshot.entries.filter(\.previewable).first?.binding.voiceID, "replacement")
        XCTAssertEqual(enumerations, 2, "The drawer and platform page reuse the assignment snapshot")
    }
}
