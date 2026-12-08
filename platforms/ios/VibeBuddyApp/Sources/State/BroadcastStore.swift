import Foundation
import Observation
import UserNotifications

public enum BroadcastFilter: String, CaseIterable, Identifiable, Sendable {
    case all
    case unplayed
    case attention

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .all: return "All"
        case .unplayed: return "Unplayed"
        case .attention: return "Attention"
        }
    }
}

public struct AppLaunchConfiguration: Equatable, Sendable {
    public let demoMode: Bool
    public let openDetail: Bool
    public let openSettings: Bool

    public init(demoMode: Bool = false, openDetail: Bool = false, openSettings: Bool = false) {
        self.demoMode = demoMode
        self.openDetail = openDetail
        self.openSettings = openSettings
    }

    public static func from(arguments: [String] = ProcessInfo.processInfo.arguments) -> AppLaunchConfiguration {
        let argSet = Set(arguments)
        return AppLaunchConfiguration(
            demoMode: argSet.contains("--demo-mode"),
            openDetail: argSet.contains("--open-detail"),
            openSettings: argSet.contains("--open-settings")
        )
    }
}

@MainActor
@Observable
public final class BroadcastStore {
    private enum DefaultsKey {
        static let playedIDs = "com.vibebuddy.app.playedBroadcastIDs"
        static let demoMode = "com.vibebuddy.app.demoModeEnabled"
        static let autoPlayQueue = "com.vibebuddy.app.autoPlayQueue"
        static let playbackSpeed = "com.vibebuddy.app.playbackSpeed"
    }

    public let player: BroadcastAudioPlayer
    private let syncService: any BroadcastSyncServicing
    private let defaults: UserDefaults

    public private(set) var liveItems: [BroadcastItem] = []
    public private(set) var demoItems: [BroadcastItem] = []
    public private(set) var playedIDs: Set<String>
    public private(set) var syncAvailability: CloudSyncAvailability = .temporarilyUnavailable
    public private(set) var isSyncing = false
    public private(set) var lastSyncedAt: Date?
    public private(set) var notificationAuthorization: UNAuthorizationStatus = .notDetermined

    public var isDemoMode: Bool {
        didSet {
            defaults.set(isDemoMode, forKey: DefaultsKey.demoMode)
            if oldValue != isDemoMode, let playing = player.currentItem, playing.isDemo != isDemoMode {
                player.stop()
            }
        }
    }

    public var autoPlayQueue: Bool {
        didSet {
            defaults.set(autoPlayQueue, forKey: DefaultsKey.autoPlayQueue)
        }
    }

    public var selectedFilter: BroadcastFilter = .all
    public var presentedDetailItem: BroadcastItem?
    public var isShowingSettings = false

    public init(
        syncService: any BroadcastSyncServicing = CloudKitBroadcastSync(),
        player: BroadcastAudioPlayer = BroadcastAudioPlayer(),
        defaults: UserDefaults = .standard,
        launchConfiguration: AppLaunchConfiguration = .from()
    ) {
        self.syncService = syncService
        self.player = player
        self.defaults = defaults

        let storedPlayed = defaults.stringArray(forKey: DefaultsKey.playedIDs) ?? []
        self.playedIDs = Set(storedPlayed)

        if defaults.object(forKey: DefaultsKey.autoPlayQueue) == nil {
            self.autoPlayQueue = true
        } else {
            self.autoPlayQueue = defaults.bool(forKey: DefaultsKey.autoPlayQueue)
        }

        if launchConfiguration.demoMode {
            self.isDemoMode = true
        } else if defaults.object(forKey: DefaultsKey.demoMode) != nil {
            self.isDemoMode = defaults.bool(forKey: DefaultsKey.demoMode)
        } else {
            self.isDemoMode = false
        }

        if let storedSpeedRaw = defaults.object(forKey: DefaultsKey.playbackSpeed) as? Float,
           let speed = PlaybackSpeed(rawValue: storedSpeedRaw) {
            player.playbackSpeed = speed
        }

        self.demoItems = applyPlayedState(to: DemoBroadcastFixtures.makeItems())
        self.liveItems = applyPlayedState(to: syncService.loadCachedBroadcasts())

        wirePlayerCallbacks()

        if launchConfiguration.openSettings {
            self.isShowingSettings = true
        } else if launchConfiguration.openDetail {
            self.presentedDetailItem = activeItems.first
        }
    }

    public var activeItems: [BroadcastItem] {
        isDemoMode ? demoItems : liveItems
    }

    public var filteredItems: [BroadcastItem] {
        switch selectedFilter {
        case .all:
            return activeItems
        case .unplayed:
            return activeItems.filter { !$0.isPlayed }
        case .attention:
            return activeItems.filter { $0.needsAttention }
        }
    }

    public var unplayedCount: Int {
        activeItems.filter { !$0.isPlayed }.count
    }

    public var attentionCount: Int {
        activeItems.filter { $0.needsAttention }.count
    }

    public func bootstrap() async {
        await refreshNotificationStatus()
        let subscriptionStatus = await syncService.ensureSubscriptions()
        syncAvailability = subscriptionStatus
        await refresh()
    }

    public func refresh() async {
        guard !isSyncing else { return }
        isSyncing = true
        defer { isSyncing = false }

        let result = await syncService.syncBroadcasts()
        syncAvailability = result.availability
        liveItems = applyPlayedState(to: result.items)
        lastSyncedAt = Date()
    }

    public func reloadCachedLiveItems() {
        liveItems = applyPlayedState(to: syncService.loadCachedBroadcasts())
    }

    public func setPlaybackSpeed(_ speed: PlaybackSpeed) {
        player.playbackSpeed = speed
        defaults.set(speed.rawValue, forKey: DefaultsKey.playbackSpeed)
    }

    public func cyclePlaybackSpeed() {
        setPlaybackSpeed(player.playbackSpeed.next)
    }

    public func play(_ item: BroadcastItem) {
        player.play(item)
    }

    public func playUnplayedQueue() {
        if let firstUnplayed = activeItems.first(where: { !$0.isPlayed }) {
            player.play(firstUnplayed)
        } else if let first = activeItems.first {
            player.play(first)
        }
    }

    public func markPlayed(_ id: String, played: Bool = true) {
        if played {
            playedIDs.insert(id)
        } else {
            playedIDs.remove(id)
        }
        persistPlayedIDs()
        demoItems = applyPlayedState(to: demoItems)
        liveItems = applyPlayedState(to: liveItems)
        if let currentDetail = presentedDetailItem, currentDetail.id == id {
            presentedDetailItem = activeItems.first { $0.id == id }
        }
    }

    public func resetDemoPlayedState() {
        for item in demoItems {
            playedIDs.remove(item.id)
        }
        persistPlayedIDs()
        demoItems = applyPlayedState(to: DemoBroadcastFixtures.makeItems())
    }

    public func enterDemoMode(autoPlay: Bool = false) {
        isDemoMode = true
        selectedFilter = .all
        if autoPlay {
            playUnplayedQueue()
        }
    }

    public func exitDemoMode() {
        isDemoMode = false
    }

    public func handleNotificationTap(broadcastID: String) async {
        reloadCachedLiveItems()
        if !liveItems.contains(where: { $0.id == broadcastID }) {
            await refresh()
        }
        if let match = liveItems.first(where: { $0.id == broadcastID }) {
            isDemoMode = false
            presentedDetailItem = match
            player.play(match)
        }
    }

    public func requestNotificationAuthorization() async {
        let center = UNUserNotificationCenter.current()
        _ = try? await center.requestAuthorization(options: [.alert, .sound, .badge])
        await refreshNotificationStatus()
    }

    public func refreshNotificationStatus() async {
        let settings = await UNUserNotificationCenter.current().notificationSettings()
        notificationAuthorization = settings.authorizationStatus
    }

    public func nextQueueItem(after currentID: String?, unplayedOnly: Bool) -> BroadcastItem? {
        let items = activeItems
        guard !items.isEmpty else { return nil }
        guard let currentID, let idx = items.firstIndex(where: { $0.id == currentID }) else {
            return unplayedOnly ? items.first(where: { !$0.isPlayed }) : items.first
        }
        let trailing = items[(idx + 1)...]
        if unplayedOnly {
            if let nextUnplayed = trailing.first(where: { !$0.isPlayed }) {
                return nextUnplayed
            }
            return items[..<idx].first(where: { !$0.isPlayed })
        }
        return trailing.first
    }

    public func previousQueueItem(before currentID: String?) -> BroadcastItem? {
        let items = activeItems
        guard !items.isEmpty else { return nil }
        guard let currentID, let idx = items.firstIndex(where: { $0.id == currentID }), idx > 0 else {
            return items.first
        }
        return items[idx - 1]
    }

    private func wirePlayerCallbacks() {
        player.onDidFinishItem = { [weak self] finished in
            self?.markPlayed(finished.id, played: true)
        }
        player.onRequestNext = { [weak self] in
            guard let self else { return nil }
            return self.nextQueueItem(after: self.player.currentItem?.id, unplayedOnly: false)
        }
        player.onAutoAdvanceNext = { [weak self] in
            guard let self, self.autoPlayQueue else { return nil }
            return self.nextQueueItem(after: self.player.currentItem?.id, unplayedOnly: true)
        }
        player.onRequestPrevious = { [weak self] in
            guard let self else { return nil }
            return self.previousQueueItem(before: self.player.currentItem?.id)
        }
    }

    private func applyPlayedState(to items: [BroadcastItem]) -> [BroadcastItem] {
        items.map { item in
            var copy = item
            copy.isPlayed = playedIDs.contains(item.id)
            return copy
        }
    }

    private func persistPlayedIDs() {
        let bounded = Array(playedIDs.prefix(100))
        defaults.set(bounded, forKey: DefaultsKey.playedIDs)
    }
}
