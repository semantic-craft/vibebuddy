import CloudKit
import SwiftUI
import UIKit
import UserNotifications

extension Notification.Name {
    static let vibeBuddyDidReceiveRemoteCue = Notification.Name("com.vibebuddy.app.didReceiveRemoteCue")
    static let vibeBuddyDidTapNotification = Notification.Name("com.vibebuddy.app.didTapNotification")
}

@MainActor
final class VibeBuddyAppDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        UNUserNotificationCenter.current().delegate = self
        #if !targetEnvironment(simulator)
        application.registerForRemoteNotifications()
        #endif
        return true
    }

    func application(
        _ application: UIApplication,
        didReceiveRemoteNotification userInfo: [AnyHashable: Any],
        fetchCompletionHandler completionHandler: @escaping (UIBackgroundFetchResult) -> Void
    ) {
        if CKNotification(fromRemoteNotificationDictionary: userInfo) != nil {
            NotificationCenter.default.post(name: .vibeBuddyDidReceiveRemoteCue, object: nil)
            completionHandler(.newData)
        } else {
            completionHandler(.noData)
        }
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        await MainActor.run {
            NotificationCenter.default.post(name: .vibeBuddyDidReceiveRemoteCue, object: nil)
        }
        return [.banner, .sound, .list]
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse
    ) async {
        let broadcastID = response.notification.request.content.userInfo[
            BroadcastWireConstants.notificationBroadcastIDKey
        ] as? String
        await MainActor.run {
            if let broadcastID {
                NotificationCenter.default.post(name: .vibeBuddyDidTapNotification, object: broadcastID)
            } else {
                NotificationCenter.default.post(name: .vibeBuddyDidReceiveRemoteCue, object: nil)
            }
        }
    }
}

@main
struct VibeBuddyApp: App {
    @UIApplicationDelegateAdaptor(VibeBuddyAppDelegate.self) private var appDelegate
    @State private var store = BroadcastStore()

    var body: some Scene {
        WindowGroup {
            RootContentView(store: store)
        }
    }
}
