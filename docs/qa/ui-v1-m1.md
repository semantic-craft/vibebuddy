# Sonori UI v1 M1 验收

日期：2026-10-12。基线：`origin/main`，分支：`codex/ui-v1-m1-menubar`。
范围：仅 M1；未实现 M2–M6，也未迁移持久数据格式。

## 变更

- 常驻 `MenuBarExtra`（`.window`），显示当前播报、暂停、跳过、手动勿扰、最近五条回报、来源连接状态头像和窗口入口。
- 三态图标：安静 `speaker.wave.2`、播报中 `waveform`、勿扰 `moon.fill`；勿扰优先。暂停、跳过、结束恢复安静。勿扰时段沿用既有设置，手动勿扰为当前运行期状态，阻止启动新的排队回报。
- 默认 `.accessory`；打开阵容或设置时 `.regular`，全部关闭后恢复 `.accessory`；关闭窗口不退出。打包加入 `LSUIElement=true`。
- 非激活 `NSPanel` 顶部居中胶囊，默认开启，设置 › 通用可以关闭。真实开始播放回报才弹出，4 秒收起；新回报重置计时。勿扰时不弹，进入勿扰或关闭开关立即收起。
- 阵容空壳和设置空壳，快捷键 ⌘L / ⌘,。阵容 › 历史完整复用原收件箱，保留筛选、原文、摘要、重播、声音编辑和接入入口。

## 验证

- `swift build`：通过。
- `swift test`：86 项，78 通过、8 跳过、0 失败。跳过项为既有的真实来源、音频验收，未设置其 opt-in 环境变量。
- 新增 `MenuBarShellTests` 五项全部通过：状态与勿扰优先级、浮层焦点与四秒重置、两窗口关闭及重开后的激活策略、试听/暂停/停止的播报状态、勿扰抑制待播并在解除后恢复队列。
- `bash scripts/build-app.sh`：release 构建、ad-hoc 签名及签名校验通过；生成的 Info.plist `LSUIElement` 为 true。只在仓库 `dist/` 构建，未安装。
- 打包应用 `--ui-smoke-test` 原生运行：13 项全部为 true，见下方清单。使用进程独立临时 inbox，关闭来源监控，未读取或使用真实 API Key、钥匙串凭据或来源数据。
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

等待约 3 秒，检查系统临时目录 `sonori-m1-smoke.json`（目录可用 `getconf DARWIN_USER_TEMP_DIR` 查到）。验收模式会打开并关闭两个窗口，最后留下菜单栏应用；可从菜单栏退出。此模式不访问正常 inbox，也不监控来源。

13 项结果：`launchAccessory`、`launchNoShellWindows`、`menuBarRegistered`、`bothWindowsOpen`、`windowsRegular`、`lineupCommandL`、`settingsCommandComma`、`closeAllAccessory`、`closeAllMenuBarRetained`、`capsuleCannotBecomeKey`、`capsulePreservesKeyWindow`、`capsulePreservesForeground`、`doNotDisturbHidesCapsule` 均为 true。

实现约束：菜单栏图标保持静态 Image，由状态变化更新；避免在 MenuBarExtra label 中使用 TimelineView。首次宿主验收曾观察到该组合持续重绘，最终版本已移除并完成隔离原生重验。
