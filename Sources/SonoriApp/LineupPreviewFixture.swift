import Foundation
import SonoriCore
import SwiftUI

@MainActor enum LineupPreviewFixture {
    static func seed(model: AppModel, store: InboxStore) {
        guard ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), ProcessInfo.processInfo.arguments.contains("--lineup-preview"), store.snapshot.agents.isEmpty else { return }
        model.perform {
            for (index, platform) in PlatformInfo.all.enumerated() {
                // Workspace-grouped platforms get several sessions so the folder tree is visible.
                let grouped = ["cursor": "local:fixture:cursor:sonori", "grok-build": "local:fixture:grok-build:%2FUsers%2Ffixture%2Fsonori"]
                for session in 0..<(grouped[platform.source] == nil ? 1 : 3) {
                    let scope = grouped[platform.source] ?? "fixture-account-\(index)"
                    var profile = AgentProfile(id: .init(source: platform.source, accountScope: scope, stableAgentID: "fixture-speaker-\(index)-\(session)"), name: platform.isShortLived ? "修复界面 \(session + 1)" : "测试助手", voice: store.defaultVoice)
                    profile.overridesDefaults = false
                    profile.isNewSession = platform.isShortLived
                    try store.save(profile)
                    try store.receive(Report(nativeID: "fixture-history", agent: profile.id, text: "隔离示例回报。", occurredAt: .now), historical: true)
                }
            }
            if let profile = store.snapshot.agents.first(where: { $0.id.source == "codex" }) {
                // Enough history for three pages (#138): number n was received n minutes ago,
                // so newest-first paging lists 1, 2, 3 … 120 in that order.
                let start = Date.now
                try store.receive((1...120).map { n in
                    let at = start.addingTimeInterval(-Double(n) * 60)
                    return Report(nativeID: "fixture-page-\(n)", agent: profile.id, text: "分页示例 \(n)/120（隔离示例，\(n) 分钟前接收）",
                                  occurredAt: at, receivedAt: at)
                }, historical: { _ in true })
                var reading = ReadingSettings()
                reading.summary = true; reading.language = .zh
                var summary = Report(nativeID: "fixture-detail-summary", agent: profile.id,
                    text: "历史详情阅读布局已完成（隔离示例）\n\n回报先展示摘要，完整原文可展开查看。对照模式同时展示两者，便于核实生成内容。\n\n已读、队列与来源接收沿用原逻辑。本条为合成样例，不代表真实服务验收。",
                    occurredAt: .now)
                summary.processed = ProcessedText(text: "摘要优先显示；需要核实时，打开原文对照。此次仅调整历史详情布局。",
                    settings: reading, model: "fixture-summary")
                try store.receive(summary, historical: true)
                var failure = Report(nativeID: "fixture-detail-failure", agent: profile.id,
                    text: "文本处理失败后保留原文（隔离示例）\n\n没有有效摘要时，完整原文直接显示。失败说明不会被折叠到处理记录里。",
                    occurredAt: .now)
                failure.summary = " \n "
                failure.textFailure = "示例：摘要服务暂不可用，原文已保留。"
                failure.failure = "示例：语音服务失败，未自动换声。"
                failure.playback = .failed
                try store.receive(failure, historical: true)
                reading.summary = false; reading.language = .en
                var translation = Report(nativeID: "fixture-detail-translation", agent: profile.id,
                    text: "全文译文对照（隔离示例）\n\n完整原文与译文均可选择复制。",
                    occurredAt: .now)
                translation.processed = ProcessedText(text: "Full translation comparison (isolated example).\n\nBoth the original and translated text can be selected and copied.",
                    settings: reading, model: "fixture-translation")
                try store.receive(translation, historical: true)
            }
        }
    }
}

/// Capture our own popover, whose bounds can extend beyond the parent window screenshot.
struct HistoryPreviewCapture: NSViewRepresentable {
    let reportID: String
    let comparesOriginal: Bool
    final class CaptureView: NSView {
        var captureKey: String?
    }
    func makeNSView(context: Context) -> CaptureView { CaptureView() }
    func updateNSView(_ view: CaptureView, context: Context) {
        let args = ProcessInfo.processInfo.arguments
        guard args.contains("--ui-smoke-test"), args.contains("--lineup-preview"),
              ["fixture-detail-summary", "fixture-detail-failure", "fixture-detail-translation"].contains(reportID) else { return }
        let key = "\(reportID)-\(comparesOriginal ? "comparison" : "reading")"
        guard view.captureKey != key else { return }
        view.captureKey = key
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak view] in
            guard let view, view.captureKey == key, let content = view.window?.contentView,
                  let bitmap = content.bitmapImageRepForCachingDisplay(in: content.bounds) else { return }
            content.cacheDisplay(in: content.bounds, to: bitmap)
            let path = FileManager.default.temporaryDirectory
                .appendingPathComponent("sonori-history-\(ProcessInfo.processInfo.processIdentifier)-\(key).png")
            try? bitmap.representation(using: .png, properties: [:])?.write(to: path)
        }
    }
}
