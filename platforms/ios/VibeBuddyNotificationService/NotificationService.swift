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
    private let lock = NSLock()
    private var contentHandler: ((UNNotificationContent) -> Void)?
    private var bestAttemptContent: UNMutableNotificationContent?
    private var fetchTask: Task<Void, Never>?

    override func didReceive(
        _ request: UNNotificationRequest,
        withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void
    ) {
        let mutableContent = (request.content.mutableCopy() as? UNMutableNotificationContent)
            ?? UNMutableNotificationContent()

        lock.withLock {
            self.contentHandler = contentHandler
            self.bestAttemptContent = mutableContent
        }

        #if targetEnvironment(simulator)
        deliver()
        #else
        guard let queryNotification = CKNotification(fromRemoteNotificationDictionary: request.content.userInfo) as? CKQueryNotification,
              let recordID = queryNotification.recordID else {
            deliver()
            return
        }

        let task = Task<Void, Never> { [weak self] in
            guard let self else { return }
            await self.fetchAndDeliver(recordID: recordID)
        }
        lock.withLock {
            self.fetchTask = task
        }
        #endif
    }

    override func serviceExtensionTimeWillExpire() {
        let task = lock.withLock { () -> Task<Void, Never>? in
            let current = fetchTask
            fetchTask = nil
            return current
        }
        task?.cancel()
        deliver()
    }

    private func fetchAndDeliver(recordID: CKRecord.ID) async {
        do {
            let container = CKContainer(identifier: BroadcastWireConstants.containerIdentifier)
            let record = try await container.privateCloudDatabase.record(for: recordID)
            let payload = try BroadcastRecordCodec.decode(record: record)
            lock.withLock {
                if let content = bestAttemptContent {
                    NotificationPayloadProcessor.apply(
                        payload: payload,
                        to: content,
                        cache: .shared
                    )
                }
            }
        } catch {
            // Keep fallback alert content if CloudKit fetch or decode fails.
        }
        deliver()
    }

    private func deliver() {
        let pending = lock.withLock { () -> (((UNNotificationContent) -> Void), UNMutableNotificationContent)? in
            guard let handler = contentHandler, let content = bestAttemptContent else {
                return nil
            }
            contentHandler = nil
            fetchTask = nil
            return (handler, content)
        }
        if let (handler, content) = pending {
            handler(content)
        }
    }
}
