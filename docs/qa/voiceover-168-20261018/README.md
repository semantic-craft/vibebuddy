# VoiceOver 阵容与设置原生验收（#168）

## 受验产物

- 分支：`codex/voiceover-168`
- 提交：`36a2769aa4d984995d36ee93461afa0f60b90402`
- 构建：`bash scripts/build-app.sh`
- `dist/Sonori.app/Contents/MacOS/Sonori` SHA-256：
  `527c03aed3175de240f19695f5bcee0f49c6bc58afb9989123277cd8081cac2f`
- 隔离实例：`Sonori QA.app`，PID `6100`，生命周期 session
  `c0b499ef1949400aa384dd5188b361d0`
- 启动方式：`python3 scripts/app-lifecycle.py run --preview lineup`
- 数据边界：进程专属临时收件箱、独立偏好、内存语音凭据；未读取真实来源、
  真实钥匙串或个人数据。

## VoiceOver 实际状态

- 实际启动 VoiceOver 并使用 VoiceOver 键盘导航；VoiceOver 修饰键由
  VoiceOver Utility 读为 `Right Option`。
- VoiceOver Utility 的 `Show caption panel` 为开启；字幕面板实际显示朗读文本。
- 本记录中的“实际读出”取自 VoiceOver AppleScript 的
  `content of last phrase`，并与屏幕上的字幕内容核对。未使用普通 Tab、
  静态 AX 标签或源码文案冒充读屏通过。

## 实际读出与可达路径

1. 阵容直接打开后，VoiceOver 读出：
   `搜索说话者或音色 search text field 阵容 – 0 位 window`
2. `⌘,` 打开设置后，VoiceOver 读出：
   `Sonori QA 通用 window Sidebar table Row 1 of 4 通用 selected has keyboard focus`
3. 从设置侧栏或阵容搜索框继续向相邻项目移动时，VoiceOver 反复读出：
   `Window dialog WindowSharingSessionButton button`
4. 尝试 VoiceOver 窗口选择器后读出：
   `Sonori QA has new dialog`
5. 在空阵容内容区曾读出：
   `application 阵容 – 0 位 window empty table`

对应的原始读出见 `voiceover-readout.txt`。界面截图只保留隔离 App 窗口，
不含其他桌面应用内容。

## 菜单栏与设置导航阻塞

**未通过菜单栏进入阵容或设置。**

复现到的客观状态：

- Sonori QA 进程下有一个 `66 × 20` 的 `AXButton` 窗口，按钮标题和名称均为
  `WindowSharingSessionButton`。在一次设置窗口前台检查中，System Events
  将同尺寸的小窗口报告为 App 的 `AXMain = true`；窗口切换后 `AXMain`
  会变化。原始属性见 `menu-extra-button.txt` 和 `ax-windows.txt`。
- VoiceOver 从阵容/设置内容移向相邻项目时，聚焦落到该小窗口的
  `WindowSharingSessionButton`，而不是代码中设置的“打开 Sonori 菜单”。
- 已尝试：`VO+M`、`VO+Shift+M`、`VO+Right/Left`、`VO+Shift+Down/Up`、
  `VO+F2`（单次与窗口选择器所需的连续两次）、`VO+Shift+F2`
  （Bring Window to Front）、关闭并重新启动 VoiceOver 后从键盘焦点项目开始。
- `VO+F2 F2` 只得到 `Sonori QA has new dialog`，没有出现可用的窗口选择列表；
  不能据此确认菜单栏图标、阵容或设置已通过 VoiceOver 进入。
- 因此“菜单栏 → 阵容 → 设置”的 VoiceOver 完整路径**未验证**。这是本轮
  可复现的客观阻塞，不把 AX 树或普通鼠标操作记为读屏通过。

## 其余可达页面的边界

- 阵容窗口可直接打开；视觉检查确认说话者行和右侧声音侧栏存在，侧栏包含名称、
  当前音色、播报风格、语速、音量、音色筛选、试听、提示规则和朗读方式。
- 设置可直接用 `⌘,` 打开；视觉检查确认通用、平台、声音与摘要、状态四个
  侧栏项，以及通用页的朗读/胶囊/启动控件、声音页的服务商连接按钮和摘要区块。
- 未取得 VoiceOver 对平台行、声音服务商按钮或声音侧栏控件的实际朗读与
  `VO+Space` 激活证据；这些项目列为未验证，不以 AX 标签替代。
- 设置中的平台页仍是主线的 `List` 实现；未复用 PR #165 的 `Form` 键盘证据
  作为本票 VoiceOver 结果。

## 截图

- `lineup-voice-drawer.png`：隔离阵容与说话者声音侧栏。
- `settings-general.png`：设置通用页。
- `settings-platform.png`：设置平台页。
- `settings-voices.png`：声音与摘要页及服务商连接入口。

## 未验证 / 未执行

- 菜单栏图标实际名称、状态和打开动作的 VoiceOver 朗读。
- 从菜单栏进入阵容、进入设置并返回的 VoiceOver 焦点顺序。
- 说话者行、声音侧栏、平台行、服务商按钮的 VoiceOver 实际朗读和激活。
- 真实钥匙串保存、删除、拒绝、取消、旧 ACL 升级；这些仍留给 #9。
- 安装、合并、关闭 #9；本验收只使用隔离实例，未安装候选。

## 系统恢复

- VoiceOver 与 VoiceOver Utility 已退出，隔离 `Sonori QA` 已退出，生命周期
  临时目录已清理。
- 结束时 `AppleKeyboardUIMode=0`、`increaseContrast=0`、`reduceMotion=0`。
  本轮开始时读到的 `AppleKeyboardUIMode` 为 `2`；结束前系统已回到 `0`，
  之后没有再改动。原始记录见 `system-state-before-restore.txt` 与
  `system-state-after-restore.txt`。
- 为观察朗读开启的字幕面板已恢复为关闭。

## 结论

本轮没有代码修改。已确认 VoiceOver 能在隔离 App 的阵容搜索框和设置通用侧栏
读出名称/角色/选中状态，但菜单栏入口及设置/阵容的连续导航被
`WindowSharingSessionButton` 小窗口阻断，无法完成工单要求的完整 VoiceOver
路径。#168 保持未完成；需要先确认该小窗口是 Sonori 的菜单栏额外窗口在
VoiceOver 下的暴露方式，或由产品/系统层面提供可访问的菜单栏入口，再复验。
