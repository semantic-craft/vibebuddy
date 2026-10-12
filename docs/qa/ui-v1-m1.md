# Sonori UI v1 M1 验收

> 本文记录历史版本的证据；当前进度只见 [HANDOFF](../HANDOFF.md)。新冒烟使用 `sonori-m1-smoke-<PID>.json` 和 `passed/failed/skipped` 三态；重放与判定见 [本轮 QA](review-fixes-20261012.md)，旧布尔值/数量不能作为新版本验收标准。

日期：2026-10-12。基线：`origin/main`，分支：`codex/ui-v1-m1-menubar`。
范围：仅 M1；未实现 M2–M6，也未迁移持久数据格式。

## 变更

- 常驻 `MenuBarExtra`（`.window`），显示当前播报、暂停、跳过、手动勿扰、最近五条回报、来源连接状态头像和窗口入口。
- 三态图标：安静 `speaker.wave.2`、播报中 `waveform`、勿扰 `moon.fill`；勿扰优先。暂停、跳过、结束恢复安静。波形与胶囊由系统语音的 didStart / didContinue 回调驱动，提交请求时不宣称已开始。勿扰时段沿用既有自动接收策略，不阻断历史手动重播；手动勿扰为当前运行期状态，会暂缓尚未开始的排队回报，包括正在准备摘要的任务。已开始的回报可以继续。
- 默认 `.accessory`；打开阵容或设置时 `.regular`，全部关闭后恢复 `.accessory`；关闭窗口不退出。打包加入 `LSUIElement=true`。
- 非激活 `NSPanel` 顶部居中胶囊，默认开启，设置 › 通用可以关闭。真实开始播放回报才弹出，4 秒收起；新回报重置计时。勿扰时不弹，进入勿扰或关闭开关立即收起。
- 阵容空壳和设置空壳，快捷键 ⌘L / ⌘,。阵容 › 历史完整复用原收件箱，保留筛选、原文、摘要、重播、声音编辑和接入入口。

## 验证

- `swift build`：通过。
- `swift test`：89 项，81 通过、8 跳过、0 失败。跳过项为既有的真实来源、音频验收，未设置其 opt-in 环境变量。
- 新增 `MenuBarShellTests` 八项全部通过：状态与勿扰优先级、浮层焦点与四秒重置、两窗口关闭及重开后的激活策略、重开非主窗口的 Dock 保留、stub 语音开始/暂停/恢复/停止与过期回调、准备期间勿扰及解除、勿扰时段历史手动重播、手动勿扰抑制待播并在解除后恢复队列。
- `bash scripts/build-app.sh`：release 构建、ad-hoc 签名及签名校验通过；生成的 Info.plist `LSUIElement` 为 true。只在仓库 `dist/` 构建，未安装。
- 打包应用 `--ui-smoke-test` 原生运行：18 项全部为 true，见下方清单。使用进程独立临时 inbox，关闭来源监控，未读取或使用真实 API Key、钥匙串凭据或来源数据。
- `git diff --check`：通过。

## M1 清单

- [x] 关掉全部窗口后应用不退出，菜单栏状态项仍注册：打包应用启动、打开两个窗口、关闭全部，验证 `NSStatusBarWindow` 仍在。
- [x] 默认没有 Dock 图标：原生应用 `.accessory`，启动没有可见阵容/设置窗口；`LSUIElement=true`。
- [x] 打开窗口临时显示 Dock 图标，全部关闭后隐藏：`.regular → .accessory` 原生检查；单元测试另覆盖复用已关闭窗口。
- [x] 三态图标正确：安静/播报/勿扰映射及勿扰优先级测试；系统试听进入波形、暂停/停止恢复安静。
- [x] 浮层不抢焦点：`nonactivatingPanel`，不能成为 key/main；原生运行前后前台进程和 key window 均未变化。
- [x] 浮层默认开启、4 秒收起、勿扰时不弹：默认值与回调门槛核对，计时和勿扰隐藏测试通过；新回报不会被旧计时器收起。
- [x] 阵容和设置空壳，⌘L / ⌘,：原生检查两个窗口显示以及 `NSMenu` 标题、按键和 Command 修饰键注册。
- [x] 现有收件箱保留：原 `MainView` 内容不改，移到阵容 › 历史，既有测试通过。
- [x] 仅 M1：无服务商接线、Grok/韩语/新来源、卡片墙、进展分级或提示音实现。

验收边界：上述宿主验收是应用内部原生状态检查和 XCTest；没有宣称人工点击、视觉截图或用户听感通过。Computer Use 对无普通窗口的菜单栏应用读取超时，未作为验收依据。当前主机为 macOS 27.0.1；保持 macOS 14 编译目标，未在 macOS 14 实机运行。

## 原生检查重放

```bash
bash scripts/build-app.sh
open -n dist/Sonori.app --args --ui-smoke-test
```

等待生成带本次 PID 的结果，按 [当前重放说明](review-fixes-20261012.md)核验。

18 项结果：`launchAccessory`、`launchNoShellWindows`、`menuBarRegistered`、`bothWindowsOpen`、`windowsRegular`、`lineupCommandL`、`settingsCommandComma`、`closeAllAccessory`、`closeAllMenuBarRetained`、`capsuleCannotBecomeKey`、`capsulePreservesKeyWindow`、`capsulePreservesForeground`、`doNotDisturbHidesCapsule`、`reopenOneClosedKeepsDock`、`reopenAllClosedHidesDock`、`reopenMenuBarRetained`、`capsuleObservedActiveShellKey`、`capsulePreservesActiveShellKey` 均为 true。

实现约束：菜单栏图标保持静态 Image，由状态变化更新；避免在 MenuBarExtra label 中使用 TimelineView。首次宿主验收曾观察到该组合持续重绘，最终版本已移除并完成隔离原生重验。

## PR #2 审阅修复（2026-10-12）

审阅固定基线 `c344330f`，初版 PR 头 `bfad98e`；仍仅 M1，未合并。

| 审阅轴 | 问题 | 修复与证据 |
|---|---|---|
| Standards | “真实开始”声明实际由语音提交驱动 | 波形与胶囊改由 didStart / didContinue 驱动；stub 在提交后不释放回调，验证不显示播报；暂停恢复与过期开始回调也受测 |
| Spec | 勿扰时段阻断历史手动重播 | 撤回播放入口对时段的统一拦截；既有自动接收抑制保持不变，手动重播测试保留原文和已读状态 |
| 正确性（并行审阅） | 准备摘要期间开启手动勿扰仍开始播报 | 原版异步回归测试三项断言失败；现在持有准备结果，解除手动勿扰后提交，开始回调后才显示播报 |
| 窗口与 Dock（主审） | 重开窗口未成为主窗口时，关另一个窗口误隐藏 Dock | 原版非主窗口重开回归测试失败；窗口观察者保留弱成员，关闭时计入其他可见/最小化窗口，不依赖成为主窗口才重新登记 |

历史 MainView、VoiceEditor、ConnectionsView 源码与 PR 基线逐字一致；未改 inbox schema、原文、筛选、摘要、接入或编辑入口。原生重验改用与菜单/快捷键相同的开窗动作，补充真实重开窗口与已聚焦窗口的焦点检查，结果带当前进程 ID。
