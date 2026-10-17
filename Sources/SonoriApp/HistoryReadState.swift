import Foundation
import Combine
import SonoriCore

/// Shared by the history count and action, independent of the visible page/filter.
@MainActor final class HistoryReadState: ObservableObject {
    @Published private(set) var counts: InboxHistoryCounts?
    @Published private(set) var failure: String?
    @Published private(set) var updating = false
    private var generation = 0
    var canMarkAllRead: Bool { !updating && (counts?.unread ?? 0) > 0 }
    var label: String { counts.map { "未读 \($0.unread) 条" } ?? "未读条数暂不可用" }

    func refresh(store: InboxStore) async {
        generation &+= 1
        let token = generation, revision = store.revision
        do {
            let result = try await store.historyCounts()
            guard token == generation, revision == store.revision, !Task.isCancelled else { return }
            counts = result
            if !updating { failure = nil }
        } catch {
            guard token == generation, revision == store.revision, !Task.isCancelled else { return }
            counts = nil
            failure = "未读统计读取失败，请重试。"
        }
    }
    func markAllRead(store: InboxStore) async {
        guard canMarkAllRead else { return }
        updating = true
        generation &+= 1
        defer { updating = false }
        do {
            try await store.markAllHistoryRead()
            await refresh(store: store)
            // refresh retains errors while an action is running; only clear once
            // the write AND its readback have succeeded.
            if counts?.unread == 0 { failure = nil }
        } catch {
            await refresh(store: store)
            failure = "操作未保存：\(AppModel.failureMessage(error))。请重试。"
        }
    }
}
