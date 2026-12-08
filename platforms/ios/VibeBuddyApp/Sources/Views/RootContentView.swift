import SwiftUI

struct RootContentView: View {
    @Bindable var store: BroadcastStore

    var body: some View {
        NavigationStack {
            BroadcastFeedView(store: store)
                .navigationDestination(item: $store.presentedDetailItem) { item in
                    BroadcastDetailView(store: store, item: item)
                }
        }
        .sheet(isPresented: $store.isShowingSettings) {
            SettingsView(store: store)
        }
        .task {
            await store.bootstrap()
        }
        .onReceive(NotificationCenter.default.publisher(for: .vibeBuddyDidReceiveRemoteCue)) { _ in
            Task { await store.refresh() }
        }
        .onReceive(NotificationCenter.default.publisher(for: .vibeBuddyDidTapNotification)) { note in
            if let broadcastID = note.object as? String {
                Task { await store.handleNotificationTap(broadcastID: broadcastID) }
            }
        }
    }
}
