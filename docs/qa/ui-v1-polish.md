# UI v1 界面修整验收（issue #13）

> 本文记录历史版本的证据；当前进度只见 [HANDOFF](../HANDOFF.md)。新冒烟使用 `sonori-m1-smoke-<PID>.json` 和 `passed/failed/skipped` 三态；重放与判定见 [本轮 QA](review-fixes-20261012.md)，旧布尔值/数量不能作为新版本验收标准。

日期：2026-10-12。独立 clone `.worktrees/ui-polish`；分支 `codex/ui-v1-polish`；PR [#15](https://github.com/semantic-craft/sonori/pull/15)。

**当前结论：最终受验代码 `7858cb613f842206502186113e5869f55ed10727` 通过标准 build、全量 test、正式打包及 34/34 隔离原生检查，达到本次合并门槛。**

## 最终验收（2026-10-12）

| 项目 | 结果 |
|---|---|
| `swift build` | 通过 |
| `swift test` | XCTest 51 项，5 项按设计跳过，0 失败；Swift Testing 45 项通过 |
| 回归 | 同值发布通知（修前 200 次，修后 0 次）、已有窗口复用、100 次请求及同步重入只创建一次、延后查窗、不同 ID 独立、早到/重复 reopen；全部通过 |
| `bash scripts/build-app.sh` | Release、ad-hoc 签名、严格签名校验通过；未安装到 Applications |
| 隔离命令 | `open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview` |
| PID | **63139**；核实命令路径为本 clone 的 `dist/Sonori.app/Contents/MacOS/Sonori`，带完整两项隔离参数 |
| JSON | `/var/folders/xv/10jyfxzd31z2c276gp0597p00000gn/T/sonori-m1-smoke.json`；mtime 晚于本次启动，processID=63139 |
| 固定证据 | `/tmp/sonori-polish-final-smoke-63139.json`；仓库保留[完整 JSON](ui-v1-polish-smoke.json) |
| 运行 | 34/34 全 true；生成结果后再次确认进程仍存活，无本实例崩溃报告；验收后退出隔离进程 |

最终日志：`/tmp/sonori-scene-final-build.log`、`/tmp/sonori-scene-final-tests.log`、`/tmp/sonori-scene-final-package.log`、`/tmp/sonori-scene-final-verification.log`。测试失败对照：`/tmp/sonori-scene-red.log`；修后：`/tmp/sonori-scene-green.log`。

### 本实例全部检查

- [x] `applicationReopenShowsLineup` = true
- [x] `bothWindowsOpen` = true
- [x] `capsuleCannotBecomeKey` = true
- [x] `capsuleObservedActiveShellKey` = true
- [x] `capsulePreservesActiveShellKey` = true
- [x] `capsulePreservesForeground` = true
- [x] `capsulePreservesKeyWindow` = true
- [x] `closeAllAccessory` = true
- [x] `closeAllMenuBarRetained` = true
- [x] `doNotDisturbHidesCapsule` = true
- [x] `hiddenMenuBarKeepsDock` = true
- [x] `launchAccessory` = true
- [x] `launchNoShellWindows` = true
- [x] `lineupCommandL` = true
- [x] `menuBarRegistered` = true
- [x] `noGlobalDrawerEscapeCommand` = true
- [x] `pauseShortcutChangesState` = true
- [x] `playbackPauseShortcut` = true
- [x] `playbackQuietShortcut` = true
- [x] `playbackSkipShortcut` = true
- [x] `previewReusesLineupWindow` = true
- [x] `quietShortcutChangesState` = true
- [x] `reopenAllClosedHidesDock` = true
- [x] `reopenMenuBarRetained` = true
- [x] `reopenOneClosedKeepsDock` = true
- [x] `restoredMenuBarHidesDock` = true
- [x] `searchCommandF` = true
- [x] `searchShortcutFocusesText` = true
- [x] `settingsCommandComma` = true
- [x] `settingsPanelRemembered` = true
- [x] `settingsPanelTitle` = true
- [x] `settingsZoomDisabled` = true
- [x] `skipShortcutHandled` = true
- [x] `windowsRegular` = true

未把自动检查当成人工视觉、完整 VoiceOver 或真机人耳试听验收；真机试听仍在 SON-10 #9 补齐。

## 场景图重入根因与修复

- 复现回归：100 次 `showMenuBar` / `panel` 同值赋值仍产生 200 次 `objectWillChange`。`@Published` 先发布，原有 `didSet` 守卫来不及阻止 App/Scene 更新。
- 改为私有发布存储 + 计算属性，在修改发布存储前比较。单独修改此处后，隔离实例 57673 已不再栈溢出，生成 JSON；因此不把“同步 openWindow 本身”写成已证实的唯一根因。
- 开窗协调器按 ID 去重、复用已有窗口；策略调整、窗口展示和激活分别入主队列，回调期间保持 pending；reopen 延后且只注册一次闭包。单测覆盖已有窗口、同轮重复/同步重入、等待期间出现窗口、不同窗口独立请求。
- 冒烟用稳定 ID `lineup`（历史页会改变标题），顺序等待窗口就绪；设置在成为 key 时重新施加禁止缩放；原模拟空格使用 A 键键码 0，改用空格 49。真实点击播放菜单与 ⇧⌘Space 已观察到“继续播放”/“已暂停”切换。
- 探针实例 62146：33/33 checks 全 true。最终增加 `previewReusesLineupWindow` 断言，需重新验证最终提交。旧失败证据保留如下。

## 正常宿主复验（2026-10-12 12:53）

受验代码：`471a288`（在 `115e16a` 上追加修复）。本节取代下文旧沙箱记录的当前状态。

| 检查 | 本次结果 |
|---|---|
| 改动范围 | 10 个文件，仅偏好幂等、激活策略去重、侧栏 Esc、直接 reopen、回归测试和 QA/STATUS/DECISIONS |
| 提交与推送 | 中文提交 `471a288` 已普通 push 到 `codex/ui-v1-polish` |
| `swift build` | 通过，使用标准命令 |
| `swift test` | 通过：XCTest 47 项，5 项按设计跳过，0 失败；Swift Testing 43 + 2 项通过 |
| `bash scripts/build-app.sh` | Release 构建、ad-hoc 签名和严格签名校验通过 |
| 隔离冒烟 | `open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview` 启动后崩溃，PID `48366` |
| 原生证据 | `Sonori-2026-10-12-125306.ips`，captureTime `2026-10-12 12:53:04.9265 +0800`，`EXC_BAD_ACCESS / SIGSEGV`，`Thread stack size exceeded due to excessive recursion` |
| smoke JSON | 未生成，不能确认任何 checks 通过；崩溃进程已退出 |

本次调用链仍由 `ShellSmokeAcceptance.run → ShellWindowOpener.open → OpenWindowAction` 打开阵容触发；重复帧是 `AppGraph.graphDidChange → GraphHost.flushTransactions → AppGraph.sceneList → AppKitWindowController.updateRootHost`。这与旧报告的菜单栏 setter 栈不同；具体重入根因尚未确定，不能仅凭单元测试判断已修好。

日志：`/tmp/sonori-polish-final-build.log`、`/tmp/sonori-polish-final-tests.log`、`/tmp/sonori-polish-final-package.log`。崩溃报告位于宿主 `~/Library/Logs/DiagnosticReports/Sonori-2026-10-12-125306.ips`。未安装软件、未读取真实来源或语音凭据。人工视觉、VoiceOver、鼠标操作和真机人耳试听未验收。

按本次用户明确分支：失败时在 PR 留中文结论、不合并。因此界面修整仍阻塞 M5；之后顺序仍为 M5 #6 → M6 #7 → SON-09 #8 → SON-10 #9（真机试听）。

## 历史：旧沙箱修复与验证

## 打开阵容时递归崩溃的修复

已核对 `Sonori-2026-10-12-114533.ips`、`Sonori-2026-10-12-114749.ips` 中的 EXC_BAD_ACCESS 与调用链：`MenuBarExtraController.observeValue → showMenuBar.setter/didSet → refreshActivation → setActivationPolicy`。第一份含 `ShellWindowOpener.open`。审查方报告 `115e16a` 在正常宿主 build/test 通过、两次打包冒烟崩溃；这不是新补丁的通过证据。

- `panel` / `showMenuBar` 的 didSet 首先比较 oldValue；同值不写偏好、不刷新策略。
- `refreshActivation` 仅在目标与现有激活策略不同的时候调用 AppKit。
- 使用可注入的激活策略边界与 UserDefaults 写入 spy 测试实际副作用；不接触真实偏好或凭据。
- 移除编辑菜单的无修饰键 Esc；仅声音侧栏保留 `.onExitCommand`，打开侧栏时聚焦其搜索框。冒烟改为检查没有全局 Esc 菜单，并把 Esc 发送到窗口响应链；实际关闭侧栏和弹窗取消行为仍需正常宿主确认。
- reopen 从 Commands 环境保存 `openWindow` 动作，直接打开阵容；不遍历菜单／匹配 ⌘L。早到的 reopen 等动作注册后执行，避免在 Commands.body 求值中同步开窗。

本轮结果：

| 检查 | 实际结果 |
|---|---|
| 修复前回归 | 已复现：100 次同值回写调用策略 setter 100 次；同步 KVO echo 重入达到测试上限 10 次；目标策略已满足仍重复调用 |
| 修复后定向测试 | `swift test --disable-sandbox --filter 'ShellPreferencesRegressionTests\|UIPolishTests'` 通过，10 项（4 项新增） |
| Debug 构建 | `swift build --disable-sandbox` 通过；不带参数的命令仍在 Package manifest 处被嵌套 sandbox 拒绝 |
| 全量测试 | `swift test --disable-sandbox` 已执行；新增 4 项通过，原有 AppKit 窗口测试仍有 9 个断言失败，原有本地音频测试仍有 4 个断言失败；实际 activationPolicy 为 -1。未放宽断言 |
| Release 打包 | 标准脚本在 manifest 处受限；生成 `.build/ui-polish-package.sh`，仅给原脚本的 swift build 添加 `--disable-sandbox`，release 构建与 ad-hoc 签名、严格签名校验通过。正式脚本未改动 |
| 打包冒烟 | 已执行 `open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview`；LaunchServices 返回 -10827 / kLSNoExecutableErr。已核实 bundle 可执行文件存在且签名校验通过，但当前受限宿主无法完成启动 |
| processID / checks | **未取得 processID；没有生成 `$TMPDIR/sonori-m1-smoke.json`。未宣称 checks 全 true** |
| Git | 即使换成独立 clone，平台仍拒绝创建当前目录 `.git/index.lock`；未产生新 commit、未 push，不改写历史 |

本轮日志：`/tmp/sonori-recursion-red.log`、`/tmp/sonori-recursion-green.log`、`/tmp/sonori-recursion-build.log`、`/tmp/sonori-recursion-tests.log`、`/tmp/sonori-recursion-package.log`。请 Grok Bot 在正常图形宿主用下面的正式命令复跑，并核对新 processID；全量测试与冒烟通过后在同一分支追加中文提交、普通 push 到 PR #15，不要 force push／合并。当前会话的 `.git` 仍被平台标为只读，换成独立 clone 本身未解除该限制。

## 修改与范围

- P1-1：使用 SwiftUI `Settings` + `TabView`，只有通用、声音服务商两个面板。面板枚举写入 UI 偏好；窗口标题跟随选择；禁止缩放和调整大小。
- P1-3：当前音色固定在筛选结果上方，保留已绑定的语言；结果先列免 Key／已配置服务商，再按服务商合并需要连接的音色数量。系统声音、豆包、千问使用显示名称；原生筛选菜单显示当前选项；星标仅收藏时填黄色。
- P2-5：卡片标题区域用真正的 Button 打开侧栏，卡片另提供辅助功能动作；试听、收藏、当前音色和来源状态带辅助功能标签／值；VoicePicker 改用语义字号。
- P2-6：新增播放菜单：⇧⌘Space 暂停／继续、⇧⌘→ 跳过、⇧⌘D 勿扰；编辑菜单提供 ⌘F 搜索；Esc 由声音侧栏局部处理。焦点通过 FocusedValues / FocusState 路由到阵容或音色搜索。
- P2-7：reopen 直接调用保存的 openWindow 动作；关闭菜单栏图标后始终保留 Dock 入口。开关与面板选择只属于界面偏好，不修改 inbox JSON。
- 已触及的来源徽标复用 `readyPaths` 与完整来源身份判断，不再解析「已连接」文案。没有新增来源采集、摘要能力或变更持久数据结构。

## 首轮实现的历史验证（递归修复之前）

1. `swift build --disable-sandbox`：通过。普通 `swift build` 在编译 Package manifest 时失败于 `sandbox-exec: sandbox_apply: Operation not permitted`；关闭的是 SwiftPM 嵌套沙箱，外层平台权限保持不变。
2. `swift test --disable-sandbox --filter 'UIPolishTests|LineupAppTests|KoreanCatalogTests|SourceMonitorTests'`：通过，XCTest 9 项 + Swift Testing 2 项。
   - 新增 6 项：可用／锁定分组与连接变化、搜索／收藏过滤与锁定数量、当前音色语言保留、面板／菜单栏偏好恢复、入口策略四种组合、两种窗口状态下的 reopen。
   - 来源监控回归增加：任意修改显示文案不改变连接状态；不同来源身份不串联；文件丢失后连接状态关闭。
3. `swift test --disable-sandbox`：已执行，**未通过**。窗口相关原有测试出现 9 个断言失败；原有本地 PCM 播放测试出现 4 个断言失败。未跳过或放宽这些断言。
   - `MenuBarShellTests.testCapsuleDoesNotBecomeKeyAndRetriggerRestartsFourSeconds`：窗口无法显示。
   - `testClosingShellWindowsRestoresAccessory`、`testReopenedNonMainWindowKeepsDockWhileOtherWindowCloses`：实际激活策略为 `NSApplicationActivationPolicy(rawValue: -1)`，不是 regular/accessory。
   - `PlaybackIntegrationTests.queuedAgentsKeepDistinctVoicesThroughNativePlayback`：本地播放未到完成态，重播断言随之失败。
4. 隔离启动已尝试：`.build/out/Products/Debug/Sonori --ui-smoke-test --lineup-preview`。日志显示 LaunchServices / `com.apple.hiservices-xpcservice` 连接无效；没有生成 `sonori-m1-smoke.json`，不能声称窗口、键盘、VoiceOver 或截图验收完成。该测试进程已通过所属执行会话 Ctrl-C 结束（退出码 130）。
5. `git diff --check`：通过。`git add` 被平台拒绝：无法创建 `.git/worktrees/ui-polish/index.lock`（`Operation not permitted`）。因此未提交、未推送、未创建 PR。

运行日志保留在 `/tmp/sonori-polish-build.log`、`/tmp/sonori-polish-tests.log`、`/tmp/sonori-polish-targeted-tests.log`、`/tmp/sonori-polish-smoke.log`。临时路径可能随宿主清理失效；上述关键结果已摘录于此。

## 正常图形宿主上的剩余验收

使用同一分支补丁、不加载开发凭据：

```sh
swift build
swift test
bash scripts/build-app.sh
open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview
```

按 [当前重放说明](review-fixes-20261012.md)核对本次 PID、三态结果和跳过原因。冒烟已扩展覆盖：两个设置面板标题与记忆、放大按钮禁用、菜单栏开关后的 Dock 策略、reopen、播放菜单三个精确快捷键与动作、⌘F 文本焦点、无全局 Esc 菜单。

人工查看：设置工具栏选中态；当前音色置顶；已连接项排前；锁定服务商折叠行；收藏色彩；Tab／Space 打开卡片、VoiceOver 标签与状态。分别检查浅色和深色外观。本次无可用截图，以上人工步骤尚未执行。

通过后更新本记录，追加提交并普通 push 到现有 PR #15。不要另开 PR、不要合并、不要 force push。

## 设计依据

[Settings](https://developer.apple.com/design/human-interface-guidelines/settings)、[Layout](https://developer.apple.com/design/human-interface-guidelines/layout)、[Color](https://developer.apple.com/design/human-interface-guidelines/color)、[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility)、[Designing for macOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-macos)、[The menu bar](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar)。本次网页读取仅返回需要 JavaScript 的页面壳；具体要求采用 issue #13 与随信审查报告 H1–H9，不声称重新核实了网页正文。
