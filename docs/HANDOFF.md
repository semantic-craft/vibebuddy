# Sonori 交接

Grok 完整接入增量（[PR #34](https://github.com/semantic-craft/sonori/pull/34)，双轴审阅与最新 S5 主线复验通过）：28 音色含 Helix；1Password 显式开发入口；真实 28 音色 TTS、ASR 转写和 release 包 Helix/Eve 原生播放通过。人耳听感待用户确认，不新增录音功能，本轮用户追加授权合并并更新本机，安装结果附 PR。见 [验收与启动入口](qa/grok-live-20261012.md)。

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

0. **界面重做 S1–S8**（[UI-PLAN](UI-PLAN.md)）：每片一个 PR，复核通过后 squash 合并。已合并：S1 [#31](https://github.com/semantic-craft/sonori/pull/31)（`b38f869`，检查器与设置切页）、S2 [#32](https://github.com/semantic-craft/sonori/pull/32)（`f933fc5`，平台注册表与徽标）、S3 [#33](https://github.com/semantic-craft/sonori/pull/33)（`9ac8f84`，菜单栏与历史弹出层）、S4 [#35](https://github.com/semantic-craft/sonori/pull/35)（`71516a8`，声音继承）、S5 [#36](https://github.com/semantic-craft/sonori/pull/36)（`c88889d`，三页设置）。各片验证见 `docs/qa/ui-sN/`。S5.5（Theme/AXID 与 S1–S5 迁移）已合并 [PR #41](https://github.com/semantic-craft/sonori/pull/41)（`7567fe0`）；[验证与截图](qa/ui-s5.5/README.md)。S6 已开 [PR #39](https://github.com/semantic-craft/sonori/pull/39)（`codex/ui-s6-20261012`）：平台侧栏、会话折叠列表、分组和完整检查器；已迁移至 S5.5 Theme／SonoriRow／IconButton／AXID，移除设计检查排除，build、test、check-design 通过；隔离冒烟 46/47（⌘F 自动焦点断言失败，真实键盘通过，见 QA）；待复核、未合并，验证与 S7 衔接边界见 [S6 QA](qa/ui-s6/README.md)。S7 已开 [PR #45](https://github.com/semantic-craft/sonori/pull/45)（`codex/ui-s7-20261012`）：短期会话默认自动接收与「新」标记，7 天隐藏／30 天移出 profile，覆盖与钉住豁免，历史名称和重播保留；[验证与截图](qa/ui-s7/README.md)，待复核、未合并。S8 待开始。**尺寸硬规则**见 UI-PLAN「尺寸硬规则」，S8 会回头清查 S1–S5。 **S6 已合并** [#39](https://github.com/semantic-craft/sonori/pull/39)（`044efa8`）。 **S7 已合并** [#45](https://github.com/semantic-craft/sonori/pull/45)（`39cd6f5`）。
1. 用户真机检查 [#9](https://github.com/semantic-craft/sonori/issues/9)：按 [SON-10 矩阵](qa/son10-release-acceptance.md)逐项确认真实来源、离线补收/恢复、Grok 与韩语试听、摘要质量、VoiceOver、首次安装及登录项；补测本轮 Edge 确认、胶囊关闭与切换 Space。公开签名/公证另行决定。
2. Pearl 原生外观已实现，待本轮 PR 审阅；沿用阵容／历史分段，设置使用原生侧栏与分组控件。构建、测试及视觉检查见 [Pearl QA](qa/pearl-ui-20261012.md)。用户审美、VoiceOver、深色模式及系统辅助显示验收仍待确认。
3. 后续按真实需求处理审阅 P2 的历史容量/主线程持久化、队列满提示及来源/URL 边界；本轮不增加存储架构、测试框架或 CI。

## 工作规则

分支 + PR；只用 squash 合并；绝不推送 main，绝不合并自己的 PR。本轮外观分支为 `codex/pearl-ui-20261012`，推送明确指定该分支，不沿用历史分支命令。不放任何密钥/机密，不读真实来源配置或试用真实凭据；只用现有 fixture 和内存凭据。只为真实修复的 bug 加必要测试。保留他人改动，决定追加到 [DECISIONS.md](DECISIONS.md)；项目约束见 [AGENTS.md](../AGENTS.md)。
