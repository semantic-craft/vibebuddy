import Foundation
import SonoriCore

@MainActor enum LineupPreviewFixture {
    static func seed(model: AppModel, store: InboxStore) {
        guard ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), ProcessInfo.processInfo.arguments.contains("--lineup-preview"), store.snapshot.agents.isEmpty else { return }
        model.perform {
            for (index, platform) in PlatformInfo.all.enumerated() {
                for session in 0..<(platform.source == "cursor" ? 3 : 1) {
                    let scope = platform.source == "cursor" ? "local:fixture:cursor:sonori" : "fixture-account-\(index)"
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
