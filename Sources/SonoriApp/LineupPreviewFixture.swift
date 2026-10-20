import Foundation
import SonoriCore
import SwiftUI

/// Isolated 「--lineup-preview」 only: a lineup like a working Mac's, so the four screens can be
/// checked by eye. Three platforms, two projects each for the project platforms, one project
/// muted, one speaker with its own prefix; every session has a start and a finished report.
@MainActor enum LineupPreviewFixture {
    static func seed(model: AppModel, store: InboxStore) {
        guard ProcessInfo.processInfo.arguments.contains("--ui-smoke-test"), ProcessInfo.processInfo.arguments.contains("--lineup-preview"), store.snapshot.agents.isEmpty else { return }
        model.perform {
            try store.update { state in
                var prefs = state.sourcePreferences ?? SourcePreferences()
                for platform in Platform.all { platform.setEnabled(true, in: &prefs) }
                state.sourcePreferences = prefs
            }
            let projects: [(String, String?)] = [("sonori", "/fixture/sonori"), ("xw-skills", "/fixture/xw-skills")]
            for platform in Platform.all {
                let scope = "local:fixture:" + platform.id
                let folders = platform.speakerPolicy == .project ? projects : [("", nil)]
                for (project, folder) in folders {
                    for session in 0..<2 {
                        let identity = AgentIdentity(source: platform.id, accountScope: scope, stableAgentID: "\(project)-\(session)")
                        let texts = ["PR #232 已合并，分支已删。", "收到，开始处理。", "脚本已改好，三个用例通过。"]
                        var finished = Report(nativeID: "turn-\(session)", agent: identity, text: texts[(session + project.count) % texts.count], occurredAt: .now.addingTimeInterval(Double(-60 * (session * 7 + project.count))), sourceStatus: "Hook 完成回报")
                        finished.hookReceipt = HookReceipt(); finished.requirementContext = "修复 \(project.isEmpty ? platform.name : project) 的界面 \(session + 1)"
                        var batch = ReportBatch(identity: identity, reports: [finished])
                        batch.workingDirectory = folder
                        try store.admit(batch)
                    }
                }
            }
            if let muted = store.snapshot.agents.first(where: { $0.id == .projectSpeaker("codex", project: "path:/fixture/xw-skills") }) {
                try store.setMuted(true, speaker: muted.id)
                try store.setPrefix("小 X 报告", for: muted.id)
            }
            try store.update { $0.persona = "sajiao" }
        }
    }
}
