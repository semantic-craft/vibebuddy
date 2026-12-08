import Foundation
import Testing
@testable import VibeBuddyApp

private final class MockSyncService: BroadcastSyncServicing, @unchecked Sendable {
    var availability: CloudSyncAvailability
    var cachedItems: [BroadcastItem]
    var syncedItems: [BroadcastItem]

    init(
        availability: CloudSyncAvailability = .available,
        cachedItems: [BroadcastItem] = [],
        syncedItems: [BroadcastItem] = []
    ) {
        self.availability = availability
        self.cachedItems = cachedItems
        self.syncedItems = syncedItems
    }

    func syncBroadcasts() async -> CloudSyncResult {
        CloudSyncResult(availability: availability, items: syncedItems)
    }

    func loadCachedBroadcasts() -> [BroadcastItem] {
        cachedItems
    }

    func ensureSubscriptions() async -> CloudSyncAvailability {
        availability
    }
}

@MainActor
@Suite("BroadcastStore Queue, Filtering & Demo Mode")
struct BroadcastStoreTests {
    private func makeEphemeralDefaults() -> UserDefaults {
        let suiteName = "com.vibebuddy.tests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: suiteName)!
        defaults.removePersistentDomain(forName: suiteName)
        return defaults
    }

    private func makeLiveItem(id: String, attention: Bool = false) -> BroadcastItem {
        BroadcastItem(
            envelope: V2BroadcastEnvelope(
                schemaVersion: 2,
                id: id,
                createdAtSecs: 1_765_070_400,
                platform: "codex",
                platformName: "Codex",
                speakerLabel: "LiveBot",
                headline: "Live \(id)",
                lead: "Lead \(id)",
                highlights: ["Point A"],
                spokenScript: "Spoken \(id)",
                styleTitle: "Brief",
                needsAttention: attention,
                hasAudio: false
            ),
            isPlayed: false,
            isDemo: false,
            audioSource: .none
        )
    }

    @Test("Launch arguments configure demo mode, detail presentation, and settings")
    func launchArgumentsRouting() {
        let demoDetailArgs = AppLaunchConfiguration.from(arguments: ["VibeBuddyApp", "--demo-mode", "--open-detail"])
        #expect(demoDetailArgs.demoMode == true)
        #expect(demoDetailArgs.openDetail == true)
        #expect(demoDetailArgs.openSettings == false)

        let defaults = makeEphemeralDefaults()
        let store = BroadcastStore(
            syncService: MockSyncService(),
            defaults: defaults,
            launchConfiguration: demoDetailArgs
        )
        #expect(store.isDemoMode == true)
        #expect(store.activeItems.count == 3)
        #expect(store.presentedDetailItem?.id == "demo-codex-complete")
        #expect(store.isShowingSettings == false)

        let settingsArgs = AppLaunchConfiguration.from(arguments: ["VibeBuddyApp", "--open-settings"])
        let settingsStore = BroadcastStore(
            syncService: MockSyncService(),
            defaults: makeEphemeralDefaults(),
            launchConfiguration: settingsArgs
        )
        #expect(settingsStore.isShowingSettings == true)
    }

    @Test("Filtering by all, unplayed, and attention updates counts accurately")
    func filteringAndPlayedTransitions() {
        let store = BroadcastStore(
            syncService: MockSyncService(),
            defaults: makeEphemeralDefaults(),
            launchConfiguration: AppLaunchConfiguration(demoMode: true)
        )

        #expect(store.activeItems.count == 3)
        #expect(store.unplayedCount == 3)
        #expect(store.attentionCount == 1)

        store.selectedFilter = .attention
        #expect(store.filteredItems.map(\.id) == ["demo-antigravity-attention"])

        store.markPlayed("demo-codex-complete", played: true)
        store.selectedFilter = .unplayed
        #expect(store.unplayedCount == 2)
        #expect(store.filteredItems.map(\.id) == ["demo-antigravity-attention", "demo-claude-english"])

        store.resetDemoPlayedState()
        #expect(store.unplayedCount == 3)
    }

    @Test("Queue navigation advances through unplayed items and supports previous")
    func queueNavigation() {
        let store = BroadcastStore(
            syncService: MockSyncService(),
            defaults: makeEphemeralDefaults(),
            launchConfiguration: AppLaunchConfiguration(demoMode: true)
        )

        let second = store.nextQueueItem(after: "demo-codex-complete", unplayedOnly: true)
        #expect(second?.id == "demo-antigravity-attention")

        store.markPlayed("demo-antigravity-attention", played: true)
        let skippedPlayed = store.nextQueueItem(after: "demo-codex-complete", unplayedOnly: true)
        #expect(skippedPlayed?.id == "demo-claude-english")

        let manualNext = store.nextQueueItem(after: "demo-codex-complete", unplayedOnly: false)
        #expect(manualNext?.id == "demo-antigravity-attention")

        let prev = store.previousQueueItem(before: "demo-claude-english")
        #expect(prev?.id == "demo-antigravity-attention")
    }

    @Test("Switching between Demo Mode and Live CloudKit items preserves played state")
    func demoToLiveSyncTransition() async {
        let live1 = makeLiveItem(id: "live-1", attention: false)
        let live2 = makeLiveItem(id: "live-2", attention: true)
        let mock = MockSyncService(availability: .available, cachedItems: [live1], syncedItems: [live1, live2])
        let defaults = makeEphemeralDefaults()

        let store = BroadcastStore(
            syncService: mock,
            defaults: defaults,
            launchConfiguration: AppLaunchConfiguration(demoMode: false)
        )
        #expect(store.isDemoMode == false)
        #expect(store.activeItems.map(\.id) == ["live-1"])

        store.markPlayed("live-1", played: true)
        await store.refresh()
        #expect(store.syncAvailability == .available)
        #expect(store.liveItems.count == 2)
        #expect(store.liveItems.first(where: { $0.id == "live-1" })?.isPlayed == true)
        #expect(store.liveItems.first(where: { $0.id == "live-2" })?.isPlayed == false)

        store.enterDemoMode()
        #expect(store.isDemoMode == true)
        #expect(store.activeItems.count == 3)

        store.exitDemoMode()
        #expect(store.isDemoMode == false)
        #expect(store.activeItems.count == 2)
    }

    @Test("Playback speed cycles 1.0x -> 1.25x -> 1.5x -> 1.0x and detects speech language")
    func speedCyclingAndSpeechLanguage() {
        let store = BroadcastStore(
            syncService: MockSyncService(),
            defaults: makeEphemeralDefaults(),
            launchConfiguration: AppLaunchConfiguration(demoMode: true)
        )
        #expect(store.player.playbackSpeed == .normal)
        store.cyclePlaybackSpeed()
        #expect(store.player.playbackSpeed == .brisk)
        store.cyclePlaybackSpeed()
        #expect(store.player.playbackSpeed == .fast)
        store.cyclePlaybackSpeed()
        #expect(store.player.playbackSpeed == .normal)

        #expect(BroadcastAudioPlayer.preferredSpeechLanguage(for: "支付模块重构完成") == "zh-CN")
        #expect(BroadcastAudioPlayer.preferredSpeechLanguage(for: "Release build ready") == "en-US")
    }
}
