# Sonori 交接

## Sonori 是什么

常驻 macOS 菜单栏的智能体回报收件箱：按稳定身份配置声音，普通完成播提示音，里程碑读原文或摘要；来源由用户选择后只读接入。

## 当前状态

本文件是唯一进度来源（2026-10-12）。菜单栏、阵容、来源设置、摘要、多服务商语音和首次引导已实现。审阅修复已由 [PR #27](https://github.com/semantic-craft/sonori/pull/27) 合并为 `dedb8c6`。原型 [PR #28](https://github.com/semantic-craft/sonori/pull/28) 已 squash 合并为 `87404d7`；用户于 2026-10-12 21:29 选定 Pearl。本轮 `codex/pearl-ui-20261012` 将 Pearl 落地为原生 SwiftUI 外观，覆盖菜单栏、阵容/声音侧栏、历史报告、来源/声音设置、胶囊和空态；仅外观，不改变接收、播放或凭据行为。

已修复摘要凭据保留/删除、Codex 坏记录与轮询基线、播放结果写盘失败后的恢复；Edge 首次发送前披露并确认；胶囊可关闭，只在当前 Space 显示单行标题。冒烟改为三态和 PID 文件。删除未使用的 SonoriUI、风格配置及图片。验证证据见 [本轮 QA](qa/review-fixes-20261012.md)。

Edge 依赖微软非官方端点，可能整段失效；免 Key 不等于离线。构建、隔离检查通过不等于真实来源、模型质量、人耳听感或正式发行验收。

## 关键文件地图

- `Sources/SonoriApp/`：`SonoriApp.swift` 入口；`MenuBarShell.swift` 窗口/胶囊；`PlaybackController.swift` 播放；`AppModel.swift` 轮询；`TextServiceCredentials.swift` 摘要凭据；`VoiceServices.swift` 语音与 Edge 确认。
- `Sources/SonoriCore/`：收件箱、稳定身份、来源读取、摘要与朗读配置。
- `Sources/SonoriAudio/`：音色目录、服务商合成与分块队列。
- `Tests/`、`scripts/build-app.sh`：回归测试与打包；`docs/qa/`：历史证据；`prototype/ui-directions/`：审美原型，非产品实现。

## 构建与运行

macOS 14+、Swift 6；在仓库根目录用非 login shell，不加载凭据：

```sh
swift build
swift test
bash scripts/build-app.sh
open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview
```

以上运行隔离实例；普通使用为 `open dist/Sonori.app`。产物仅 ad-hoc 签名，不复制到 Applications。冒烟结果在系统临时目录 `sonori-m1-smoke-<PID>.json`，核对 PID、三态结果与跳过原因。

## 剩余工作（按优先级）

<<<<<<< HEAD
0. **界面重做 S1–S8**（[UI-PLAN](UI-PLAN.md)）：每片一个 PR，复核通过后 squash 合并。进度：S1 已开 [PR #31](https://github.com/semantic-craft/sonori/pull/31)，完成隔离复验，待审阅、未合并（`codex/ui-s1-20261012`）；检查器与设置切页的验证见 [S1 QA](qa/ui-s1/README.md)。S2 已开 [PR #32](https://github.com/semantic-craft/sonori/pull/32)，实现平台注册表、徽标与显示名规则，待审阅、未合并（`codex/ui-s2-20261012`），验证见 [S2 QA](qa/ui-s2/README.md)。S3 已开 [PR #33](https://github.com/semantic-craft/sonori/pull/33)（`codex/ui-s3-20261012`）：300pt 菜单栏、最近六条重播／右键操作、待播清空和最近 50 条历史弹出层；待审阅、未合并，验证见 [S3 QA](qa/ui-s3/README.md)。S4 已开 [PR #35](https://github.com/semantic-craft/sonori/pull/35)（`codex/ui-s4-20261012`）：实现声音继承、三档规则与覆盖切换；构建、全量测试、隔离界面验证与最终 47/47 冒烟通过，待审阅、未合并，见 [S4 QA](qa/ui-s4/README.md)。S5 已开 [PR #36](https://github.com/semantic-craft/sonori/pull/36)（`codex/ui-s5-20261012`）：三页设置、平台详情与默认设置、服务连接 sheet 和即时应用；构建、全量测试及最终 47/47 隔离冒烟通过，待审阅、未合并，验证见 [S5 QA](qa/ui-s5/README.md)。S6 已开 [PR #39](https://github.com/semantic-craft/sonori/pull/39)（`codex/ui-s6-20261012`）：平台侧栏、会话折叠列表、分组和完整检查器；待审阅、未合并，验证与 S7 衔接边界见 [S6 QA](qa/ui-s6/README.md)。S7–S8 待开始。
||||||| c88889d
0. **界面重做 S1–S8**（[UI-PLAN](UI-PLAN.md)）：每片一个 PR，复核通过后 squash 合并。进度：S1 已开 [PR #31](https://github.com/semantic-craft/sonori/pull/31)，完成隔离复验，待审阅、未合并（`codex/ui-s1-20261012`）；检查器与设置切页的验证见 [S1 QA](qa/ui-s1/README.md)。S2 已开 [PR #32](https://github.com/semantic-craft/sonori/pull/32)，实现平台注册表、徽标与显示名规则，待审阅、未合并（`codex/ui-s2-20261012`），验证见 [S2 QA](qa/ui-s2/README.md)。S3 已开 [PR #33](https://github.com/semantic-craft/sonori/pull/33)（`codex/ui-s3-20261012`）：300pt 菜单栏、最近六条重播／右键操作、待播清空和最近 50 条历史弹出层；待审阅、未合并，验证见 [S3 QA](qa/ui-s3/README.md)。S4 已开 [PR #35](https://github.com/semantic-craft/sonori/pull/35)（`codex/ui-s4-20261012`）：实现声音继承、三档规则与覆盖切换；构建、全量测试、隔离界面验证与最终 47/47 冒烟通过，待审阅、未合并，见 [S4 QA](qa/ui-s4/README.md)。S5 已开 [PR #36](https://github.com/semantic-craft/sonori/pull/36)（`codex/ui-s5-20261012`）：三页设置、平台详情与默认设置、服务连接 sheet 和即时应用；构建、全量测试及最终 47/47 隔离冒烟通过，待审阅、未合并，验证见 [S5 QA](qa/ui-s5/README.md)。S6–S8 待开始。
=======
0. **界面重做 S1–S8**（[UI-PLAN](UI-PLAN.md)）：每片一个 PR，复核通过后 squash 合并。已合并：S1 [#31](https://github.com/semantic-craft/sonori/pull/31)（`b38f869`，检查器与设置切页）、S2 [#32](https://github.com/semantic-craft/sonori/pull/32)（`f933fc5`，平台注册表与徽标）、S3 [#33](https://github.com/semantic-craft/sonori/pull/33)（`9ac8f84`，菜单栏与历史弹出层）、S4 [#35](https://github.com/semantic-craft/sonori/pull/35)（`71516a8`，声音继承）、S5 [#36](https://github.com/semantic-craft/sonori/pull/36)（`c88889d`，三页设置）。各片验证见 `docs/qa/ui-sN/`。S6 进行中；S7–S8 待开始。**尺寸硬规则**见 UI-PLAN「尺寸硬规则」，S8 会回头清查 S1–S5。
>>>>>>> origin/main
1. 用户真机检查 [#9](https://github.com/semantic-craft/sonori/issues/9)：按 [SON-10 矩阵](qa/son10-release-acceptance.md)逐项确认真实来源、离线补收/恢复、Grok 与韩语试听、摘要质量、VoiceOver、首次安装及登录项；补测本轮 Edge 确认、胶囊关闭与切换 Space。公开签名/公证另行决定。
2. Pearl 原生外观已实现，待本轮 PR 审阅；沿用阵容／历史分段，设置使用原生侧栏与分组控件。构建、测试及视觉检查见 [Pearl QA](qa/pearl-ui-20261012.md)。用户审美、VoiceOver、深色模式及系统辅助显示验收仍待确认。
3. 后续按真实需求处理审阅 P2 的历史容量/主线程持久化、队列满提示及来源/URL 边界；本轮不增加存储架构、测试框架或 CI。

## 工作规则

分支 + PR；只用 squash 合并；绝不推送 main，绝不合并自己的 PR。本轮外观分支为 `codex/pearl-ui-20261012`，推送明确指定该分支，不沿用历史分支命令。不放任何密钥/机密，不读真实来源配置或试用真实凭据；只用现有 fixture 和内存凭据。只为真实修复的 bug 加必要测试。保留他人改动，决定追加到 [DECISIONS.md](DECISIONS.md)；项目约束见 [AGENTS.md](../AGENTS.md)。
