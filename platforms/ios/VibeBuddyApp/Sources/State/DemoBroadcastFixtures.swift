import Foundation

public enum DemoBroadcastFixtures {
    public static let audioResourceNames: [String] = [
        "demo-codex-complete",
        "demo-antigravity-attention",
        "demo-claude-english"
    ]

    public static func makeItems(referenceDate: Date = Date()) -> [BroadcastItem] {
        let nowSecs = Int64(referenceDate.timeIntervalSince1970)

        let codex = V2BroadcastEnvelope(
            schemaVersion: BroadcastWireConstants.supportedSchemaVersion,
            id: "demo-codex-complete",
            createdAtSecs: nowSecs - 120,
            platform: "codex",
            platformName: "Codex",
            speakerLabel: "架构师 · 婷婷",
            headline: "支付模块重构完成，42 项单测全绿",
            lead: "已完成 CheckoutService 异步化改造并消除全部竞态告警，分支已就绪可合并。",
            highlights: [
                "新增幂等令牌校验，重复扣款风险清零",
                "42 项单元测试与集成回归全部通过（耗时 1 分 18 秒）",
                "变更范围收敛在 4 个文件，无外部 API 破坏"
            ],
            spokenScript: "Codex 架构师已完成支付模块重构，全部 42 项单元测试通过，耗时 1 分 18 秒。现在可以审查变更并合并分支。",
            styleTitle: "干练播报",
            needsAttention: false,
            hasAudio: true
        )

        let antigravity = V2BroadcastEnvelope(
            schemaVersion: BroadcastWireConstants.supportedSchemaVersion,
            id: "demo-antigravity-attention",
            createdAtSecs: nowSecs - 420,
            platform: "antigravity",
            platformName: "Antigravity",
            speakerLabel: "巡检员 · Reed",
            headline: "生产库迁移发现不可逆索引变更，等待确认",
            lead: "迁移脚本尝试删除旧复合索引 idx_orders_legacy，已自动暂停，请在 Mac 端确认后再放行。",
            highlights: [
                "受影响表：orders（约 180 万行，预计锁表 12 秒）",
                "已生成在线无锁替代方案 MIG-204B 供直接选用",
                "当前工作区未做不可逆写入，可随时安全恢复"
            ],
            spokenScript: "Antigravity 提醒你注意：生产数据库迁移脚本发现一处不可逆索引变更，已暂停执行，等待你在电脑端确认后再继续。",
            styleTitle: "重点提醒",
            needsAttention: true,
            hasAudio: true
        )

        let claude = V2BroadcastEnvelope(
            schemaVersion: BroadcastWireConstants.supportedSchemaVersion,
            id: "demo-claude-english",
            createdAtSecs: nowSecs - 960,
            platform: "claude-code",
            platformName: "Claude Code",
            speakerLabel: "Release Bot · Samantha",
            headline: "VibeBuddy 2.0 Release Archive Ready",
            lead: "Zero compiler warnings across Swift 6 strict concurrency and all 28 verification checks passed.",
            highlights: [
                "iOS 2.0 archive signed cleanly for com.vibebuddy.app (Build 75)",
                "App Store static audit passed with zero restricted entitlements",
                "Bundled demo audio verified under 40 KB per M4A clip"
            ],
            spokenScript: "Claude Code finished the release build for VibeBuddy 2.0. Zero compiler warnings, all 28 checks passed, and the archive is ready for TestFlight.",
            styleTitle: "Executive Brief",
            needsAttention: false,
            hasAudio: true
        )

        return [
            BroadcastItem(
                envelope: codex,
                isPlayed: false,
                isDemo: true,
                audioSource: .bundledResource(name: "demo-codex-complete")
            ),
            BroadcastItem(
                envelope: antigravity,
                isPlayed: false,
                isDemo: true,
                audioSource: .bundledResource(name: "demo-antigravity-attention")
            ),
            BroadcastItem(
                envelope: claude,
                isPlayed: false,
                isDemo: true,
                audioSource: .bundledResource(name: "demo-claude-english")
            )
        ]
    }
}
