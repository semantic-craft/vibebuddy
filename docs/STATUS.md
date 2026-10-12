# 现在到哪 / 下一步

更新于 2026-10-12；以下是当日 GitHub 与当前主线的快照。后续以对应 PR、issue 和验收记录核对，不从界面占位推断完成。

## 已合并

| PR | 交付 |
|---|---|
| [#1](https://github.com/semantic-craft/sonori/pull/1) | 本机闭环 App、Edge TTS 免 Key 语音与 UI v1 规格 |
| [#2](https://github.com/semantic-craft/sonori/pull/2) | M1：菜单栏外壳、窗口生命周期与非激活胶囊 |
| [#3](https://github.com/semantic-craft/sonori/pull/3) | M2：部门阵容、声音侧栏、收藏及预设包 |
| [#4](https://github.com/semantic-craft/sonori/pull/4) | M3：声音服务商、云端播放与显式备用声音 |
| [#10](https://github.com/semantic-craft/sonori/pull/10) | 旧票据状态与 UI v1、GitHub issue 对齐 |

当前入口是菜单栏、阵容（含历史）与设置。来源手动接入和既有摘要配置保留在阵容的历史页；设置中的独立来源与摘要页面仍待后续实现。

## 进行中与下一步

| 状态 | 工作项 | 依赖 |
|---|---|---|
| 进行中 | M4 Grok 语音与韩语：[issue #5](https://github.com/semantic-craft/sonori/issues/5)，[PR #11](https://github.com/semantic-craft/sonori/pull/11) | M3 已合并 |
| 待做 | M5 来源自动发现与 Cursor 只读：[issue #6](https://github.com/semantic-craft/sonori/issues/6) | 按 UI v1 后续里程碑推进 |
| 待做 | M6 两档提示与摘要：[issue #7](https://github.com/semantic-craft/sonori/issues/7) | M5 |
| 待做 | SON-09 引导与独立分发：[issue #8](https://github.com/semantic-craft/sonori/issues/8) | M5、M6 |
| 待做 | SON-10 发布验收：[issue #9](https://github.com/semantic-craft/sonori/issues/9) | M4–M6、SON-09 #8 |

界面修整批次排在 M4 合并之后。本次文档补齐对应 UI 审查 P2-12，不代表该修整批次或任何里程碑已经完成。

## 验收边界与入口

- [M1 验收](qa/ui-v1-m1.md)、[M2 验收](qa/ui-v1-m2.md)、[M3 验收](qa/ui-v1-m3.md) 保存各版本的构建、测试、隔离原生检查与限制。M2 视觉验收仍有记录中的缺口；不能把程序状态检查当作视觉通过。
- M3 已记录 Edge 本机播放及用户听到的确认；真实钥匙串读写与收费服务商调用未验收，不能据此宣称所有服务商均已通过实际试听。
- 本地 App 为 ad-hoc 签名构建；Developer ID 签名、公证与正式分发不在已交付范围。
- 产品目标与里程碑验收标准见 [UI v1 规格](planning/backlog/voice-app/SPEC-ui-v1.md)，历史票据入口见 [backlog](planning/backlog/README.md)。
- 使用说明见 [README](../README.md)，开发、隔离运行和 PR 约定见 [AGENTS](../AGENTS.md)。
