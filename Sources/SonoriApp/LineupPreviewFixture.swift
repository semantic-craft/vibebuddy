import Foundation
import SonoriCore
import SwiftUI

@MainActor enum LineupPreviewFixture {
    static func seed(model: AppModel, store: InboxStore) {
        guard ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), ProcessInfo.processInfo.arguments.contains("--lineup-preview"), store.snapshot.agents.isEmpty else { return }
        model.perform {
            for (index, platform) in Platform.all.enumerated() {
                // Two sessions per platform so the speaker rows have something to roll up.
                for session in 0..<2 {
                    let scope = "fixture-account-\(index)"
                    var profile = AgentProfile(id: .init(source: platform.id, accountScope: scope, stableAgentID: "fixture-speaker-\(index)-\(session)"), name: platform.isShortLived ? "修复界面 \(session + 1)" : "测试助手", voice: store.defaultVoice)
                    profile.overridesDefaults = false
                    profile.isNewSession = platform.isShortLived
                    try store.save(profile)
                    try store.receive(Report(nativeID: "fixture-history", agent: profile.id, text: "隔离示例回报。", occurredAt: .now), historical: true)
                }
            }
        }
    }
}
