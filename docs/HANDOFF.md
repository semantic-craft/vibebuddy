# Sonori 交接

## Sonori 是什么

常驻 macOS 菜单栏的智能体回报收件箱：按稳定身份配置声音，普通完成播提示音，里程碑读原文或摘要；来源由用户选择后只读接入。

## 当前状态

本文件是唯一进度来源（2026-10-12）。菜单栏、阵容、来源设置、摘要、多服务商语音和首次引导已实现。审阅修复位于 `codex/review-fixes-20261012`，基于 `44fa68a`，本轮以 PR 交付，不合并。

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

1. 用户真机检查 [#9](https://github.com/semantic-craft/sonori/issues/9)：按 [SON-10 矩阵](qa/son10-release-acceptance.md)逐项确认真实来源、离线补收/恢复、Grok 与韩语试听、摘要质量、VoiceOver、首次安装及登录项；补测本轮 Edge 确认、胶囊关闭与切换 Space。公开签名/公证另行决定。
2. 审美原型：先对照现有 A（菜单栏骨架）+ B（阵容墙）原型，选少量典型状态做静态调整，由用户选定外观，再拆成小 PR 实现并原生核验。此轮不扩展产品功能。
3. 后续按真实需求处理审阅 P2 的历史容量/主线程持久化、队列满提示及来源/URL 边界；本轮不增加存储架构、测试框架或 CI。

## 工作规则

分支 + PR；只用 squash 合并；绝不推送 main，绝不合并自己的 PR。当前分支推送必须使用 `git push -u origin codex/review-fixes-20261012`。不放任何密钥/机密，不读真实来源配置或试用真实凭据；只用现有 fixture 和内存凭据。只为真实修复的 bug 加必要测试。保留他人改动，决定追加到 [DECISIONS.md](DECISIONS.md)；项目约束见 [AGENTS.md](../AGENTS.md)。
