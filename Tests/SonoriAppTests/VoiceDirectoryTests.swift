import XCTest
import AVFoundation
import AppKit
import Combine
import SonoriCore
@testable import SonoriApp

/// The installed system voices a test controls; the directory may enumerate off the main thread.
final class InstalledVoices: @unchecked Sendable {
    private let lock = NSLock()
    private var current: [VoiceDirectory.SystemVoice]
    private var count = 0, offMain = 0
    init(_ voices: [VoiceDirectory.SystemVoice]) { current = voices }
    var voices: [VoiceDirectory.SystemVoice] {
        get { lock.withLock { current } }
        set { lock.withLock { current = newValue } }
    }
    var enumerations: Int { lock.withLock { count } }
    var enumerationsOffMain: Int { lock.withLock { offMain } }
    func enumerate() -> [VoiceDirectory.SystemVoice] {
        lock.withLock { count += 1; if !Thread.isMainThread { offMain += 1 }; return current }
    }
}

@MainActor final class VoiceDirectoryTests: XCTestCase {
    func testConsumersShareOneEnumerationWhileSnapshotIsValid() {
        let voice = LineupVoice(provider: "system", voiceID: "ja-female", name: "Fixture", language: "ja-JP")
        let installed = InstalledVoices([.init(binding: voice, isFemale: true)])
        let directory = VoiceDirectory(enumerate: installed.enumerate)
        XCTAssertEqual(installed.enumerations, 0, "Construction must not enumerate before a consumer needs the directory")
        for _ in 0..<20 {
            XCTAssertEqual(directory.snapshot.systemVoices, [voice])
            XCTAssertEqual(directory.snapshot.entries.filter(\.previewable).map(\.binding), [voice])
            XCTAssertEqual(directory.snapshot.presets.first { $0.0 == "日语女声组（系统）" }?.1, [voice])
        }
        XCTAssertEqual(installed.enumerations, 1, "Re-rendering and opening another consumer must reuse the effective snapshot")
    }
    func testSavingAnOldSelectionRejectsRemovedVoiceEvenBeforeNotification() throws {
        let old = LineupVoice(provider: "system", voiceID: "old", name: "Old", language: "ja-JP")
        let new = LineupVoice(provider: "system", voiceID: "new", name: "New", language: "ja-JP")
        let installed = InstalledVoices([.init(binding: old)])
        let directory = VoiceDirectory(enumerate: installed.enumerate)
        let selection = try XCTUnwrap(directory.snapshot.systemVoices.first)
        installed.voices = [.init(binding: new)]
        XCTAssertThrowsError(try directory.ensureAvailable([selection]))
        XCTAssertEqual(directory.snapshot.systemVoices, [new], "A save-time refresh must also update other consumers")
        XCTAssertNoThrow(try directory.ensureAvailable([new]))
        let multilingual = LineupVoice(provider: "grok", voiceID: "ara", name: "Ara", language: "ja-JP")
        XCTAssertNoThrow(try directory.ensureAvailable([multilingual]), "System availability must not reinterpret provider languages")
        XCTAssertEqual(multilingual.language, "ja-JP")
    }
    func testDirectoryChangeInvalidatesOnceForAllPages() async {
        let center = NotificationCenter()
        let installed = InstalledVoices([.init(binding: .init(provider: "system", voiceID: "old", name: "Old", language: "en-US"))])
        let directory = VoiceDirectory(notifications: center, enumerate: installed.enumerate)
        XCTAssertEqual(directory.snapshot.systemVoices.first?.voiceID, "old")
        installed.voices = [.init(binding: .init(provider: "system", voiceID: "new", name: "New", language: "en-US"))]
        let changed = expectation(description: "visible consumers are invalidated")
        let observation = directory.objectWillChange.sink { changed.fulfill() }
        center.post(name: AVSpeechSynthesizer.availableVoicesDidChangeNotification, object: nil)
        await fulfillment(of: [changed], timeout: 1)
        observation.cancel()
        for _ in 0..<5 { XCTAssertEqual(directory.snapshot.systemVoices.first?.voiceID, "new") }
        XCTAssertEqual(installed.enumerations, 2)
    }
    /// Opening a window activates the app. Returning to the foreground re-checks the
    /// installed voices off the main thread and re-renders pages only when they changed.
    func testForegroundRechecksOffTheMainThreadAndPublishesOnlyChanges() async {
        let center = NotificationCenter()
        let installed = InstalledVoices([.init(binding: .init(provider: "system", voiceID: "old", name: "Old", language: "en-US"))])
        let directory = VoiceDirectory(notifications: center, enumerate: installed.enumerate)
        XCTAssertEqual(directory.snapshot.systemVoices.first?.voiceID, "old")
        var published = 0
        let observation = directory.objectWillChange.sink { published += 1 }
        defer { observation.cancel() }

        center.post(name: NSApplication.didBecomeActiveNotification, object: nil)
        for _ in 0..<200 where installed.enumerations < 2 { try? await Task.sleep(for: .milliseconds(5)) }
        try? await Task.sleep(for: .milliseconds(50))
        XCTAssertEqual(published, 0, "unchanged voices must not re-render every open page")
        XCTAssertEqual(directory.snapshot.systemVoices.first?.voiceID, "old")

        installed.voices = [.init(binding: .init(provider: "system", voiceID: "new", name: "New", language: "en-US"))]
        center.post(name: NSApplication.didBecomeActiveNotification, object: nil)
        for _ in 0..<200 where published == 0 { try? await Task.sleep(for: .milliseconds(5)) }
        XCTAssertEqual(published, 1)
        let before = installed.enumerations
        XCTAssertEqual(directory.snapshot.systemVoices.first?.voiceID, "new", "the refreshed directory is ready without another read")
        XCTAssertEqual(installed.enumerations, before)
        XCTAssertEqual(installed.enumerationsOffMain, 2, "both foreground checks enumerated off the main thread")
    }
    func testOnboardingDoesNotSaveRemovedSelectionAndCanSaveReplacement() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let old = LineupVoice(provider: "system", voiceID: "old", name: "Old", language: "en-US")
        let new = LineupVoice(provider: "system", voiceID: "new", name: "New", language: "en-US")
        let installed = InstalledVoices([.init(binding: old)])
        let directory = VoiceDirectory(enumerate: installed.enumerate)
        let flow = OnboardingController(store: store, voiceDirectory: directory)
        let identity = AgentIdentity(source: "fixture", accountScope: "local", stableAgentID: "speaker")
        var profile = AgentProfile(id: identity, name: "Fixture", voice: .init(voiceID: "old", language: "en-US"))
        profile.overridesDefaults = true
        try store.save(profile)
        try store.update { $0.connections = [.init(path: "fixture", scope: "local", sessionID: "speaker", source: "fixture")] }
        XCTAssertEqual(directory.snapshot.systemVoices, [old])
        installed.voices = [.init(binding: new)]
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
        let installed = InstalledVoices([.init(binding: .init(provider: "system", voiceID: "second", name: "Second", language: "en-US"))])
        let directory = VoiceDirectory(enumerate: installed.enumerate)
        let identity = AgentIdentity(source: "grok-bot-cache", accountScope: "fixture", stableAgentID: "new-bot")
        let model = AppModel(store: store, startMonitoring: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()), voiceDirectory: directory,
            sourceRoots: SourceRoots(home: root), sourceAttach: { _, _, _, _, _ in CodexBatch(identity: identity, reports: []) })
        var defaults = PlatformDefaults(); defaults.voice = .init(voiceID: "first", language: "en-US"); defaults.automaticallySeparateVoices = true
        try store.update { var prefs = SourcePreferences(); prefs.defaults = ["grok-bot-cache": defaults]; $0.sourcePreferences = prefs }
        try store.save(AgentProfile(id: .init(source: "grok-bot-cache", accountScope: "fixture", stableAgentID: "existing"), name: "Existing", voice: defaults.voice!))
        XCTAssertEqual(model.voiceDirectory.snapshot.systemVoices.first?.voiceID, "second")
        installed.voices = [.init(binding: .init(provider: "system", voiceID: "replacement", name: "Replacement", language: "en-US"))]
        directory.invalidate()
        await model.attach(root.appendingPathComponent("fixture.json"), source: "grok-bot-cache", expectedIdentity: identity)
        let added = try XCTUnwrap(store.snapshot.agents.first { $0.id == identity })
        XCTAssertEqual(added.automaticVoice?.voiceID, "replacement")
        XCTAssertEqual(installed.enumerations, 2)
        XCTAssertEqual(model.voiceDirectory.snapshot.entries.filter(\.previewable).first?.binding.voiceID, "replacement")
        XCTAssertEqual(installed.enumerations, 2, "The drawer and platform page reuse the assignment snapshot")
    }
}
