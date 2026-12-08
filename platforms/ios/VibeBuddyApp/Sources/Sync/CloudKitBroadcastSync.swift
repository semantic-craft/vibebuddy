import CloudKit
import Foundation

public enum CloudSyncAvailability: Equatable, Sendable {
    case available
    case simulatorUnavailable
    case missingEntitlement
    case noAccount
    case restricted
    case temporarilyUnavailable
    case error(String)

    public var isSynced: Bool {
        self == .available
    }

    public var shortLabel: String {
        switch self {
        case .available: return "iCloud Connected"
        case .simulatorUnavailable: return "Simulator (Offline)"
        case .missingEntitlement: return "iCloud Not Provisioned"
        case .noAccount: return "Sign in to iCloud"
        case .restricted: return "iCloud Restricted"
        case .temporarilyUnavailable: return "iCloud Temporarily Offline"
        case .error: return "iCloud Sync Error"
        }
    }

    public var detailMessage: String {
        switch self {
        case .available:
            return "Private iCloud database synced via \(BroadcastWireConstants.containerIdentifier)."
        case .simulatorUnavailable:
            return "CloudKit push and private sync are disabled on Simulator. Use Demo Mode to preview full audio playback."
        case .missingEntitlement:
            return "CloudKit entitlement is unavailable in this build. Enable Demo Mode to preview sample broadcasts."
        case .noAccount:
            return "Sign in with the same Apple ID as VibeBuddy Mac in iOS Settings to receive broadcasts."
        case .restricted:
            return "iCloud access is restricted on this device."
        case .temporarilyUnavailable:
            return "iCloud is temporarily unavailable. Pull to refresh in a moment."
        case .error(let message):
            return message
        }
    }
}

public struct CloudSyncResult: Equatable, Sendable {
    public let availability: CloudSyncAvailability
    public let items: [BroadcastItem]

    public init(availability: CloudSyncAvailability, items: [BroadcastItem]) {
        self.availability = availability
        self.items = items
    }
}

public protocol BroadcastSyncServicing: Sendable {
    func syncBroadcasts() async -> CloudSyncResult
    func loadCachedBroadcasts() -> [BroadcastItem]
    func ensureSubscriptions() async -> CloudSyncAvailability
}

public final class CloudKitBroadcastSync: BroadcastSyncServicing, @unchecked Sendable {
    private static let changeTokenDefaultsKey = "com.vibebuddy.app.cues.zoneChangeToken"

    private let cache: SharedBroadcastCache
    private let defaults: UserDefaults

    public init(
        cache: SharedBroadcastCache = .shared,
        defaults: UserDefaults = .standard
    ) {
        self.cache = cache
        self.defaults = defaults
    }

    public func loadCachedBroadcasts() -> [BroadcastItem] {
        cache.loadAll().map { entry in
            let audioSource: BroadcastAudioSource
            if let url = entry.audioFileURL {
                audioSource = .cachedFile(url)
            } else {
                audioSource = .none
            }
            return BroadcastItem(
                envelope: entry.envelope,
                isPlayed: false,
                isDemo: false,
                audioSource: audioSource
            )
        }
    }

    public func ensureSubscriptions() async -> CloudSyncAvailability {
        guard let container = resolvedContainer() else {
            return unavailableReason()
        }
        let status = await checkAccountStatus(container: container)
        guard status == .available else { return status }

        let database = container.privateCloudDatabase
        let zone = CKRecordZone(zoneID: BroadcastRecordCodec.cuesZoneID())
        _ = try? await database.save(zone)

        let subscriptions: [(String, CueKind)] = [
            (BroadcastWireConstants.otherSubscriptionID, .other),
            (BroadcastWireConstants.questionSubscriptionID, .question)
        ]

        for (subscriptionID, kind) in subscriptions {
            let predicate = NSPredicate(format: "kind == %@", kind.rawValue)
            let subscription = CKQuerySubscription(
                recordType: BroadcastWireConstants.recordType,
                predicate: predicate,
                subscriptionID: subscriptionID,
                options: [.firesOnRecordCreation]
            )
            subscription.zoneID = BroadcastRecordCodec.cuesZoneID()

            let info = CKSubscription.NotificationInfo()
            info.alertBody = "New VibeBuddy broadcast"
            info.soundName = "default"
            info.shouldSendMutableContent = true
            info.shouldSendContentAvailable = true
            subscription.notificationInfo = info

            _ = try? await database.save(subscription)
        }

        return .available
    }

    public func syncBroadcasts() async -> CloudSyncResult {
        guard let container = resolvedContainer() else {
            return CloudSyncResult(availability: unavailableReason(), items: loadCachedBroadcasts())
        }

        let status = await checkAccountStatus(container: container)
        guard status == .available else {
            return CloudSyncResult(availability: status, items: loadCachedBroadcasts())
        }

        let database = container.privateCloudDatabase
        let zoneID = BroadcastRecordCodec.cuesZoneID()

        do {
            var token = loadChangeToken()
            var moreComing = true
            while moreComing {
                let response = try await database.recordZoneChanges(inZoneWith: zoneID, since: token)
                for (_, modificationResult) in response.modificationResultsByID {
                    guard case .success(let modification) = modificationResult else { continue }
                    if let payload = try? BroadcastRecordCodec.decode(record: modification.record) {
                        _ = try? cache.save(envelope: payload.envelope, audioData: payload.audioData)
                    }
                }
                token = response.changeToken
                saveChangeToken(token)
                moreComing = response.moreComing
            }
            return CloudSyncResult(availability: .available, items: loadCachedBroadcasts())
        } catch let ckError as CKError where ckError.code == .zoneNotFound || ckError.code == .changeTokenExpired {
            clearChangeToken()
            _ = try? await database.save(CKRecordZone(zoneID: zoneID))
            return CloudSyncResult(availability: .available, items: loadCachedBroadcasts())
        } catch {
            return CloudSyncResult(
                availability: .error(error.localizedDescription),
                items: loadCachedBroadcasts()
            )
        }
    }

    private func resolvedContainer() -> CKContainer? {
        #if targetEnvironment(simulator)
        return nil
        #else
        guard hasCloudKitProvisioning() else { return nil }
        return CKContainer(identifier: BroadcastWireConstants.containerIdentifier)
        #endif
    }

    private func unavailableReason() -> CloudSyncAvailability {
        #if targetEnvironment(simulator)
        return .simulatorUnavailable
        #else
        return .missingEntitlement
        #endif
    }

    private func hasCloudKitProvisioning() -> Bool {
        // An embedded mobileprovision or ubiquitous container indicates CloudKit entitlements are signed.
        if Bundle.main.path(forResource: "embedded", ofType: "mobileprovision") != nil {
            return true
        }
        return FileManager.default.ubiquityIdentityToken != nil
    }

    private func checkAccountStatus(container: CKContainer) async -> CloudSyncAvailability {
        do {
            let status = try await container.accountStatus()
            switch status {
            case .available: return .available
            case .noAccount: return .noAccount
            case .restricted: return .restricted
            case .temporarilyUnavailable: return .temporarilyUnavailable
            case .couldNotDetermine: return .temporarilyUnavailable
            @unknown default: return .temporarilyUnavailable
            }
        } catch {
            return .error(error.localizedDescription)
        }
    }

    private func loadChangeToken() -> CKServerChangeToken? {
        guard let data = defaults.data(forKey: Self.changeTokenDefaultsKey) else { return nil }
        return try? NSKeyedUnarchiver.unarchivedObject(ofClass: CKServerChangeToken.self, from: data)
    }

    private func saveChangeToken(_ token: CKServerChangeToken?) {
        guard let token,
              let data = try? NSKeyedArchiver.archivedData(withRootObject: token, requiringSecureCoding: true) else {
            return
        }
        defaults.set(data, forKey: Self.changeTokenDefaultsKey)
    }

    private func clearChangeToken() {
        defaults.removeObject(forKey: Self.changeTokenDefaultsKey)
    }
}
