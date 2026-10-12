# 现在到哪 / 下一步

更新于 2026-10-12；以下是当日 GitHub 与当前主线的快照。后续以对应 PR、issue 和验收记录核对，不从界面占位推断完成。

远端并发变化：2026-10-12 14:03:31，PR #17 由其他操作合并为 `2867efed14d4a79e8ceffeb066c91c1073de377e`；14:04:16，#6 被关闭。本轮审查修复另走 `codex/ui-v1-m5-review-fixes` 的[待审 PR #19](https://github.com/semantic-craft/sonori/pull/19)，未执行合并或关票；真实来源验收仍未完成。

## 已合并

| PR | 交付 |
|---|---|
| [#1](https://github.com/semantic-craft/sonori/pull/1) | 本机闭环 App、Edge TTS 免 Key 语音与 UI v1 规格 |
| [#2](https://github.com/semantic-craft/sonori/pull/2) | M1：菜单栏外壳、窗口生命周期与非激活胶囊 |
| [#3](https://github.com/semantic-craft/sonori/pull/3) | M2：部门阵容、声音侧栏、收藏及预设包 |
| [#4](https://github.com/semantic-craft/sonori/pull/4) | M3：声音服务商、云端播放与显式备用声音 |
| [#10](https://github.com/semantic-craft/sonori/pull/10) | 旧票据状态与 UI v1、GitHub issue 对齐 |
| [#11](https://github.com/semantic-craft/sonori/pull/11) | M4：Grok 语音与韩语音色（真机人耳试听待补，见 [M4 验收](qa/ui-v1-m4.md)） |
| [#12](https://github.com/semantic-craft/sonori/pull/12) | 决策台账 [DECISIONS.md](DECISIONS.md) |
| [#14](https://github.com/semantic-craft/sonori/pull/14) | AGENTS.md、STATUS 与 README 入口规范 |
| [#17](https://github.com/semantic-craft/sonori/pull/17) | M5 初版：来源发现与 Cursor 只读，合并 `2867efe`；审查修补见 #18 / #19，真实验收待 #9 |
| [#15](https://github.com/semantic-craft/sonori/pull/15) | 界面修整：设置、声音侧栏、无障碍、快捷键与入口；修复递归重入，34/34 隔离原生检查通过（[验收](qa/ui-v1-polish.md)） |

M4 与界面修整均已合并；PR #15 于 2026-10-12 squash 合并为 `c0a086af1528f4d80de621d56ef07b2079d01390`，#13 已关闭，最终隔离实例 63139 的 34 项检查通过。M5 初版 PR #17 已由其他操作合并，审查修复仍待单独合并，真实来源验收仍待完成。Grok 与韩语真机人耳试听待 SON-10（#9）补齐。当前入口是菜单栏、阵容（含历史）与设置。主线来源配置已迁至设置，既有摘要入口位于通用页；本修补将历史收为列表与详情两栏。M6 独立摘要页仍待实现。

## 进行中与下一步

| 状态 | 工作项 | 依赖 |
|---|---|---|
| 进行中（未合并） | M5 修补 [issue #18](https://github.com/semantic-craft/sonori/issues/18) / [PR #19](https://github.com/semantic-craft/sonori/pull/19)：确认、Cursor 待机、扫描轮询解耦、Yobiru、错误隐私、快捷键与历史两栏；最终 build/test/打包通过，XCTest 112 项（8 跳过）、Swift Testing 46 项；PID 46030 的 42/42 checks 通过（一次搜索焦点失败与重放证据均保留）。逐项验证见 [M5 QA](qa/ui-v1-m5.md)。本补丁待审、不合并；真实来源仍待 SON-10 #9 | M5 已合并为 `2867efe`；下一项 M6 #7 |
| 待做 | M6 两档提示与摘要：[issue #7](https://github.com/semantic-craft/sonori/issues/7)（并入审查 P2-8、P2-9） | M5 |
| 待做 | SON-09 引导与独立分发：[issue #8](https://github.com/semantic-craft/sonori/issues/8) | M5、M6 |
| 待做 | SON-10 发布验收：[issue #9](https://github.com/semantic-craft/sonori/issues/9) | M4–M6、SON-09 #8 |

分批安排与理由记在 [决策台账](DECISIONS.md)。本页对应 UI 审查 P2-12；每个 PR 都要同步更新本页和决策台账。

## 验收边界与入口

- [M1 验收](qa/ui-v1-m1.md)、[M2 验收](qa/ui-v1-m2.md)、[M3 验收](qa/ui-v1-m3.md) 保存各版本的构建、测试、隔离原生检查与限制。M2 视觉验收仍有记录中的缺口；不能把程序状态检查当作视觉通过。
- M3 已记录 Edge 本机播放及用户听到的确认；真实钥匙串读写与收费服务商调用未验收，不能据此宣称所有服务商均已通过实际试听。
- 本地 App 为 ad-hoc 签名构建；Developer ID 签名、公证与正式分发不在已交付范围。
- 产品目标与里程碑验收标准见 [UI v1 规格](planning/backlog/voice-app/SPEC-ui-v1.md)，历史票据入口见 [backlog](planning/backlog/README.md)。
- 使用说明见 [README](../README.md)，开发、隔离运行和 PR 约定见 [AGENTS](../AGENTS.md)，方向与取舍见 [决策台账](DECISIONS.md)。
