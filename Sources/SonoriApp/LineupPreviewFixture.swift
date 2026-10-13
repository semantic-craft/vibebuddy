import Foundation
import SonoriCore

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

        }
    }
}
