import AppKit
import XCTest
@testable import SonoriMacOS

@MainActor
final class BufferedControlsTests: XCTestCase {
    func testStatusHeadlineUpdatesWithoutTriggeringLineupStore() throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--lineup-preview"]}"#)
        defer { bridge.shutdown() }

        XCTAssertEqual(bridge.statusHeadlineStore.value, "安静待命")
        XCTAssertEqual(bridge.statusHeadlineStore.emissionCount, 0)
        XCTAssertEqual(bridge.lineupStore.emissionCount, 0)

        try bridge.dispatch(.toggleQuiet(true))
        XCTAssertEqual(bridge.statusHeadlineStore.value, "勿扰模式")
        XCTAssertEqual(bridge.lineupStore.emissionCount, 0)

        try bridge.dispatch(.toggleQuiet(false))
        try bridge.dispatch(.setPaused(true))
        XCTAssertEqual(bridge.statusHeadlineStore.value, "已暂停")
        XCTAssertEqual(bridge.lineupStore.emissionCount, 0)

        try bridge.dispatch(.setPaused(false))
        try bridge.dispatch(.setBroadcastMode(.silentBulletin))
        XCTAssertEqual(bridge.statusHeadlineStore.value, "静音简报")
        XCTAssertEqual(bridge.lineupStore.emissionCount, 0)
        XCTAssertGreaterThan(bridge.statusHeadlineStore.emissionCount, 0)
    }

    func testThrottledSliderCoalescesDragCommitsImmediatelyWhenNotEditingAndFlushesOnScopeChange() async throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--lineup-preview"]}"#)
        defer { bridge.shutdown() }

        let speakerA = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/sonori")
        let speakerB = SpeakerIdentity.platformSpeaker("codex")
        try bridge.dispatch(.selectLineupSpeaker(speakerA))

        let model = ThrottledSliderModel(initialValue: 1.0)
        model.waitForDelay = { XCTAssertEqual($0, 80_000_000) }
        let decodeBeforeDrag = bridge.snapshotDecodeCount

        model.setEditing(true)
        for step in 1...30 {
            let next = 1.0 + Double(step) * (0.25 / 30.0)
            model.setDraft(next) { val in
                bridge.send(.setSpeakerRate(speaker: speakerA, rateMilli: UInt16(max(0, (val * 1000).rounded()))))
            }
            XCTAssertEqual(model.value, next, accuracy: 1e-9)
        }
        XCTAssertEqual(bridge.snapshotDecodeCount, decodeBeforeDrag)
        let throttle = try XCTUnwrap(model.throttleTask)
        await throttle.value
        XCTAssertEqual(bridge.snapshotDecodeCount, decodeBeforeDrag + 1)
        XCTAssertEqual(bridge.snapshot.voiceDrawer.rateMilli, 1250)

        for step in 31...60 {
            let next = 1.25 + Double(step - 30) * (0.20 / 30.0)
            model.setDraft(next) { val in
                bridge.send(.setSpeakerRate(speaker: speakerA, rateMilli: UInt16(max(0, (val * 1000).rounded()))))
            }
            XCTAssertEqual(model.value, next, accuracy: 1e-9)
        }
        model.setEditing(false)

        XCTAssertLessThanOrEqual(bridge.snapshotDecodeCount - decodeBeforeDrag, 2)
        XCTAssertEqual(bridge.snapshot.voiceDrawer.rateMilli, 1450)

        model.setDraft(1.25) { val in
            bridge.send(.setSpeakerRate(speaker: speakerA, rateMilli: UInt16(max(0, (val * 1000).rounded()))))
        }
        XCTAssertEqual(bridge.snapshot.voiceDrawer.rateMilli, 1250)

        model.setEditing(true)
        model.flush()
        model.syncExternal(1.15, scopeChanged: false)
        XCTAssertEqual(model.value, 1.15, accuracy: 1e-9)

        model.setEditing(true)
        model.setDraft(0.75) { val in
            bridge.send(.setSpeakerRate(speaker: speakerA, rateMilli: UInt16(max(0, (val * 1000).rounded()))))
        }
        try bridge.dispatch(.selectLineupSpeaker(speakerB))
        let speakerBRate = Double(bridge.snapshot.voiceDrawer.rateMilli) / 1000.0
        model.syncExternal(speakerBRate, scopeChanged: true)

        XCTAssertEqual(model.value, 1.0, accuracy: 1e-9)
        XCTAssertEqual(bridge.snapshot.voiceDrawer.rateMilli, 1000)

        try bridge.dispatch(.selectLineupSpeaker(speakerA))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.rateMilli, 750)
    }

    func testDebouncedTextCoalescesTypingIgnoresEchoedSyncAdoptsExternalAndFlushesOnScopeChange() async throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--lineup-preview"]}"#)
        defer { bridge.shutdown() }

        let speakerA = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/sonori")
        let speakerB = SpeakerIdentity.platformSpeaker("codex")
        try bridge.dispatch(.selectLineupSpeaker(speakerA))

        let model = DebouncedTextModel(initialText: "", delayNs: 30_000_000)
        model.waitForDelay = { XCTAssertEqual($0, 30_000_000) }
        let decodeBeforeTyping = bridge.snapshotDecodeCount

        var pending: [Task<Void, Never>] = []
        for draft in ["先", "先说", "先说结", "先说结论"] {
            model.updateDraft(draft) { cue in
                bridge.send(.setCustomDeliveryCue(speaker: speakerA, cue: cue))
            }
            pending.append(try XCTUnwrap(model.debounceTask))
        }
        XCTAssertTrue(model.hasPendingEdit)
        XCTAssertEqual(model.text, "先说结论")
        XCTAssertEqual(bridge.snapshotDecodeCount, decodeBeforeTyping)

        for task in pending { await task.value }
        XCTAssertFalse(model.hasPendingEdit)
        XCTAssertEqual(bridge.snapshotDecodeCount, decodeBeforeTyping + 1)
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "先说结论")

        model.updateDraft("先说结论！") { cue in
            bridge.send(.setCustomDeliveryCue(speaker: speakerA, cue: cue))
        }
        model.syncExternal("先说结论", scopeChanged: false)
        XCTAssertEqual(model.text, "先说结论！")

        model.flush()
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "先说结论！")

        try bridge.dispatch(.setCustomDeliveryCue(speaker: speakerA, cue: "外部更新"))
        model.syncExternal("外部更新", scopeChanged: false)
        XCTAssertEqual(model.text, "外部更新")

        model.updateDraft("仅A草稿") { [speaker = speakerA] cue in
            bridge.send(.setCustomDeliveryCue(speaker: speaker, cue: cue))
        }
        try bridge.dispatch(.selectLineupSpeaker(speakerB))
        model.syncExternal(bridge.snapshot.voiceDrawer.deliveryCue, scopeChanged: true)

        XCTAssertEqual(model.text, "")
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "")

        try bridge.dispatch(.selectLineupSpeaker(speakerA))
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "仅A草稿")
    }

    func testDebouncedTextSuppressesCommitDuringCompositionClearsOnBackspaceAndCancelsStaleDraftOnExternalReset() async throws {
        let bridge = try SonoriBridge(cliJson: #"{"args":["--ui-smoke-test","--lineup-preview"]}"#)
        defer { bridge.shutdown() }

        let speakerA = SpeakerIdentity(source: "codex", sessionId: "project:/Users/dev/sonori")
        try bridge.dispatch(.selectLineupSpeaker(speakerA))

        var composing = true
        let retried = XCTestExpectation(description: "composition defers three debounce intervals")
        retried.expectedFulfillmentCount = 3
        var compositionChecks = 0
        let model = DebouncedTextModel(initialText: "", delayNs: 30_000_000, isComposing: {
            compositionChecks += 1
            if compositionChecks <= 3 { retried.fulfill() }
            return composing
        })
        model.waitForDelay = { interval in
            XCTAssertEqual(interval, 30_000_000)
            await Task.yield()
        }
        let decode0 = bridge.snapshotDecodeCount

        model.updateDraft("nihao") { cue in
            bridge.send(.setCustomDeliveryCue(speaker: speakerA, cue: cue))
        }
        let composingTask = try XCTUnwrap(model.debounceTask)
        let outcome = await XCTWaiter.fulfillment(of: [retried], timeout: 1)
        XCTAssertEqual(outcome, .completed)
        XCTAssertGreaterThanOrEqual(compositionChecks, 3)
        XCTAssertTrue(model.hasPendingEdit)
        XCTAssertEqual(bridge.snapshotDecodeCount, decode0)

        composing = false
        model.updateDraft("你好") { cue in
            bridge.send(.setCustomDeliveryCue(speaker: speakerA, cue: cue))
        }
        let committed = try XCTUnwrap(model.debounceTask)
        await composingTask.value
        await committed.value
        XCTAssertFalse(model.hasPendingEdit)
        XCTAssertEqual(bridge.snapshotDecodeCount, decode0 + 1)
        XCTAssertEqual(bridge.snapshot.voiceDrawer.deliveryCue, "你好")
        model.syncExternal("你好", scopeChanged: false)

        let decode1 = bridge.snapshotDecodeCount
        model.updateDraft("你好啊") { cue in
            bridge.send(.setCustomDeliveryCue(speaker: speakerA, cue: cue))
        }
        XCTAssertTrue(model.hasPendingEdit)
        let backspaced = try XCTUnwrap(model.debounceTask)
        model.updateDraft("你好") { cue in
            bridge.send(.setCustomDeliveryCue(speaker: speakerA, cue: cue))
        }
        XCTAssertFalse(model.hasPendingEdit)
        await backspaced.value
        XCTAssertEqual(bridge.snapshotDecodeCount, decode1)

        model.updateDraft("将被外部重置覆盖") { cue in
            bridge.send(.setCustomDeliveryCue(speaker: speakerA, cue: cue))
        }
        XCTAssertTrue(model.hasPendingEdit)
        let reset = try XCTUnwrap(model.debounceTask)
        model.syncExternal("", scopeChanged: false)
        XCTAssertFalse(model.hasPendingEdit)
        XCTAssertEqual(model.text, "")
        await reset.value
        XCTAssertEqual(bridge.snapshotDecodeCount, decode1)
        XCTAssertEqual(model.text, "")
    }

    func testAnnouncePrefixCoordinationAndAppDelegateWillTerminateUnmountsShellWindows() async throws {
        let bridge = try SonoriBridge(
            cliJson: #"{"args":["--ui-smoke-test","--lineup-preview","--open-settings"]}"#
        )
        defer { bridge.shutdown() }

        let model = DebouncedTextModel(initialText: "", delayNs: 30_000_000)
        model.waitForDelay = { XCTAssertEqual($0, 30_000_000) }
        let decode0 = bridge.snapshotDecodeCount
        model.updateDraft("【新】") { committed in
            bridge.send(.setPrefixMode(mode: bridge.snapshot.settings.announce.prefixMode, customPrefix: committed))
        }
        XCTAssertTrue(model.hasPendingEdit)
        let adopted = try XCTUnwrap(model.debounceTask)
        model.adoptAsDispatched()
        try bridge.dispatch(.setPrefixMode(mode: .custom, customPrefix: model.text))
        XCTAssertFalse(model.hasPendingEdit)
        XCTAssertEqual(bridge.snapshotDecodeCount, decode0 + 1)
        XCTAssertEqual(bridge.snapshot.settings.announce.prefixMode, .custom)
        XCTAssertEqual(bridge.snapshot.settings.announce.customPrefix, "【新】")

        await adopted.value
        XCTAssertEqual(bridge.snapshotDecodeCount, decode0 + 1)

        let prefixView = AnnouncePrefixControls(bridge: bridge, prefixMode: .custom, customPrefix: "【新】")
        prefixView.layoutSubtreeIfNeeded()

        let delegate = AppDelegate(
            bridge: bridge,
            activationPolicySink: RecordingActivationPolicySink(),
            installStatusItem: false,
            showWindowsOnScreen: false
        )
        delegate.reconcile(with: bridge.snapshot)
        XCTAssertTrue(delegate.mountedShellWindows.contains(.lineup))
        XCTAssertTrue(delegate.mountedShellWindows.contains(.settings))

        delegate.applicationWillTerminate(Notification(name: NSApplication.willTerminateNotification))
        XCTAssertTrue(delegate.mountedShellWindows.isEmpty)
    }
}
