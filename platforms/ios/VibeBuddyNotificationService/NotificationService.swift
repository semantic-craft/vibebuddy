import CloudKit
import Foundation
import UserNotifications

enum NotificationPayloadProcessor {
    static func apply(
        payload: DecodedBroadcastPayload,
        to content: UNMutableNotificationContent,
        cache: SharedBroadcastCache
    ) {
        content.title = payload.notificationTitle
        content.subtitle = payload.notificationSubtitle
        content.body = payload.notificationBody
        content.sound = .default
        content.interruptionLevel = payload.isTimeSensitive ? .timeSensitive : .active

        var userInfo = content.userInfo
        userInfo[BroadcastWireConstants.notificationBroadcastIDKey] = payload.envelope.id
        content.userInfo = userInfo

        _ = try? cache.save(envelope: payload.envelope, audioData: payload.audioData)
    }
}

final class NotificationService: UNNotificationServiceExtension, @unchecked Sendable {
    private var contentHandler: ((UNNotificationContent) -> Void)?
    private var bestAttemptContent: UNMutableNotificationContent?
    private var fetchTask: Task<Void, Never>?

    override func didReceive(
        _ request: UNNotificationRequest,
        withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void
    ) {
        self.contentHandler = contentHandler
        let mutableContent = (request.content.mutableCopy() as? UNMutableNotificationContent)
            ?? UNMutableNotificationContent()
        self.bestAttemptContent = mutableContent

        #if targetEnvironment(simulator)
        contentHandler(mutableContent)
        #else
        guard let queryNotification = CKNotification(fromRemoteNotificationDictionary: request.content.userInfo) as? CKQueryNotification,
              let recordID = queryNotification.recordID else {
            contentHandler(mutableContent)
            return
        }

        fetchTask = Task { [weak self] in
            defer { self?.fetchTask = nil }
            do {
                let container = CKContainer(identifier: BroadcastWireConstants.containerIdentifier)
                let record = try await container.privateCloudDatabase.record(for: recordID)
                let payload = try BroadcastRecordCodec.decode(record: record)
                NotificationPayloadProcessor.apply(
                    payload: payload,
                    to: mutableContent,
                    cache: .shared
                )
            } catch {
                // Keep original fallback alert content if CloudKit fetch or decode fails.
            }
            contentHandler(mutableContent)
        }
        #endif
    }

    override func serviceExtensionTimeWillExpire() {
        fetchTask?.cancel()
        fetchTask = nil
        if let contentHandler, let bestAttemptContent {
            contentHandler(bestAttemptContent)
        }
    }
}
