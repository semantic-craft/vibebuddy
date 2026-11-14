# LESSONS

Format: one-line rule — reason — evidence — Seen N×.

2026-10-14 起新条目改用四行格式（照 [magpie 错题本](https://github.com/yetone/magpie/blob/2fbbd1694598b9ecde15df2b03ec73fabcff37a1/LESSONS.md)），旧条目保留原样：

```
### 原生宿主迁移必须接回原有品牌图形
- 出事：MSIME 迁移后的 `BrandTileView` 把品牌路径映射成 CPU、波形等通用系统符号，用户 2026-11-14 发现平台图标全部失真。
- 修复：平台随包保留原始 App 图标，恢复 OpenAI 与服务商品牌路径；打包复制 SwiftPM 资源 bundle。
- Done right: `BrandArtworkTests.testAgentTilesRenderTheirOriginalAppArtwork` 对比真实图标与组件渲染像素，改动前四个平台均失败；打包后在隔离阵容窗口核对。
- Seen 1x (2026-11-14)

### 一句话规则
- 出事的 commit/issue 和后果
- 修复的 commit
- Done right: 做对的例子
- Seen Nx (YYYY-MM-DD, ...)
```

同一条教训在 3 个不同日子出现，就升为 AGENTS.md 的硬规则，并在这里注明去向。

### 常驻菜单栏应用的悬浮面板必须锁死 hidesOnDeactivate = false，状态栏须保留原生右键兜底退出菜单与 QA 徽标
- 出事：v0.15.0（`837772b`）裸用 `NSPanel` 承载 `MenuBarPanel`，命中 AppKit 默认 `hidesOnDeactivate == true`，且 `AppDelegate.reconcile` 在 `.accessory` 非活跃态下用 `makeKeyAndOrderFront` 而非 `orderFrontRegardless`，点击铃铛后面板在 WindowServer 中不可见且无右键原生退出入口；QA 菜单栏也未标「QA」。
- 修复：本分支抽出唯一 `NSPanel` 基类 `ResidentOverlayPanel`（`final var hidesOnDeactivate` 锁死 `false`、统一 `presentOverlay(makeKeyPanel:)`），三块悬浮面板全部继承它；`SuzuStatusController` 支持左键开面板、右键／Ctrl+左键弹原生 `NSMenu`（含阵容、设置、勿扰、退出）及 `com.sonori.agentvoice.qa` 的 `QA` 标题徽标，并在 `scripts/check-rust-migration.py` 禁止直接继承 `NSPanel` 或写 `hidesOnDeactivate = true`。
- Done right: `MenuBarCorrectnessTests` 直接查 `CGWindowListCopyWindowInfo([.optionOnScreenOnly])` 确认面板真实上屏与再点收起，覆盖右键原生菜单四项动作、QA 徽标与 `hidesOnDeactivate` 不可变锁；静态门禁随 `scripts/check` 每次必跑。
- Seen 1x (2026-11-11)

### 跳过当前播报只能取消这一条，不能动全局音频取消代数
- 出事：#405（`b89d461`，2026-11-12 08:34 Asia/Shanghai）把音频中断改成单调 `audio_cancel_epoch` 后，`UserIntent::SkipPlayback` 仍派发全局 `RuntimeCommand::StopPlayback`，却把当前回报留在 `queued_report_ids` 里且状态还是 `Playing`。结果铃铛卡在 `Speaking`、胶囊不关，后面排队的回报也被同一代取消代数误杀。
- 修复：#407（`13786a9`，2026-11-12 09:44 Asia/Shanghai）用 `CoreState::current_skippable_report_id` 把当前或队首回报标为 `Skipped` 并移出队列，新增只针对该 `report_id` 的 `RuntimeCommand::SkipReport`；`SilentBulletin` 仍走 `StopPlayback` 推进取消代数。
- Done right: `c_abi_skip_playback_clears_speaking_and_preserves_following_queued_item` 在 `skipPlayback` 后断言铃铛不再是 `Speaking`、后续排队条目保留；`c_abi_silent_bulletin_stop_playback_does_not_overwrite_skipped_with_played` 确认静默公告栏仍通过 `StopPlayback` 推进取消代数。
- Seen 1x (2026-11-12)

### 菜单栏面板被动关闭不得抢前台，也不得把后台窗口抬到前面
- 出事：#405（`b89d461`，2026-11-12 08:34 Asia/Shanghai）的 `AppDelegate.reconcile` 用 `wasMenuPanelOpen`，在菜单栏面板被动关闭时对已打开的后台「阵容」或「设置」调用 `makeKeyAndOrderFront`，并执行 `NSApplication.shared.activate(ignoringOtherApps: true)`，把前台从其他应用抢走。
- 修复：#407（`13786a9`，2026-11-12 09:44 Asia/Shanghai）删掉这条被动抬窗路径，只有用户显式打开窗口时才走 `AppDelegate.openAndFocusShellWindow(_:)`，不改 `HostShellMachine.key_window` 的既有不变量。
- Done right: `testDismissingMenuBarPanelDoesNotHijackFocusWhileExplicitOpenBringsBackgroundLineupFront` 断言被动关闭时 `lineup` 不会压过 `auxWin` 的 z-order；显式打开仍会把目标窗提到前面。
- Seen 1x (2026-11-12)

### 菜单栏与胶囊面板须按内容适配、瞬时关闭，并把关闭代次同步回宿主
- 出事：`144f88d`（2026-11-11 21:24 Asia/Shanghai）红测复现菜单栏面板在三条回报后高度不够，⌘⇧D／⌘,／⌘L／⌘Q 快捷键失效或关窗后宿主 `menuBar.isPanelOpen` 仍为开；`resignKey` 或取消后，下一次快照（新回报）会把面板再拉起来。胶囊 `dismissImmediately()` 不同步到宿主，随后的 `setPaused` 会让胶囊复活。此时默认分支已是上午合入的 v0.15.0（#404，`837772b`）。#405（`b89d461`，2026-11-12 08:34）合入后，`MenuBarPanel.apply` 在面板已显示时调用 `setContentSize` 却固定 `frame.origin.y`，三条回报把面板向上撑过状态栏，而不是从 `frame.maxY` 向下长。
- 修复：#405（`b89d461`）将菜单栏面板改为 `.borderless` + `.nonactivatingPanel`、`.transient`，按 `fittingSize` 适配高度并夹紧到状态项所在屏 `visibleFrame`；关闭或失焦递交宿主并推进 dismissal generation，后续快照不得复活，同时以单调取消代数替代音频中断布尔位以避免跳过状态被覆盖为已播。#407（`13786a9`，2026-11-12 09:44）在可见面板改尺寸时保留 `frame.maxY`，使增高向下展开。
- Done right: `testMenuBarPanelFitsThreeDeliveriesHandlesShortcutsAndSyncsTransientDismissal` 断言三条回报后面板高度 ≥ `fittingSize`、快捷键生效且打开设置／阵容后面板关闭、`resignKey` 后新回报不复活；`testCapsuleDismissalSyncsToHostAndPreventsResurrectionOnNextSnapshot` 断言胶囊关闭后 `capsule.isVisible` 为假，且随后的宿主状态变更不会把它再打开。`MenuBarCorrectnessTests` 里可见面板的 `frame.maxY` 断言：三条回报增高后 `anchoredPanel.frame.maxY` 不得上移。
- Seen 2x (2026-11-11, 2026-11-12)

### 菜单栏可见性要看实际像素，状态栏项存在和 isVisible 都不够
- 出事：2026-11-10 日常安装验收中，Sonori 状态栏项、模板图和 `isVisible` 均正常，Dimble 仍将实际铃铛收起；只查原生对象会漏掉这一层。Apple 的 [NSStatusItem.isVisible 文档](https://developer.apple.com/documentation/appkit/nsstatusitem/isvisible)也明确空间不足时仍可返回 true。
- 修复：本次用真实日常 App 的系统截图与辅助功能入口验证显示、隐藏、同位置恢复和点击面板；临时退出 Dimble 排除其影响后恢复运行，按用户选择保留其设置并将互操作限制写入 HANDOFF。
- Done right: 单元测试、原生对象、系统像素与日常安装分别记录证据。菜单栏管理程序造成的隐藏单独核实，不把对象存在或其他图标的替代启动器当作原铃铛显示通过。
- Seen 1x (2026-11-10)

### 原生状态栏项必须随显示设置双向收敛，宿主回归必须进入统一检查
- 出事：#380 将 SwiftUI 的 `MenuBarExtra(isInserted:)` 改成手工管理 `NSStatusItem`，隐藏后未重建；#384 的真实 AppKit 回归和隔离 App 设置操作均复现重新开启后状态项仍为空。原 `scripts/check` 漏跑 Swift 测试，使宿主回归与已取消回合开始音的旧断言一起漏检。
- 修复：`SuzuStatusController.update` 在显示时先幂等创建再配置，保留禁用系统安装的测试策略；`scripts/check` 构建 Rust ABI 库并运行原生 Swift 测试。
- Done right: 用真实状态栏项验证隐藏、恢复、图形、重复更新复用与点击打开面板；`scripts/test-check.py` 验证统一入口实际调度原生测试并清除开发凭据，运行 `scripts/check` 复验。
- Seen 1x (2026-11-10)

### 完成 native 迁移后，桌面 UI 不得再引入 WKWebView／内联 HTML／curl 胶水
- 出事：#378（`c4773e0`，2026-11-08 18:21 Asia/Shanghai）在 #376（`52c4997`，17:48）刚完成 7-crate Rust + GPUI 迁移并删除旧 Swift 源之后，于 `sonori-macos-sys` 用 `WKWebView` 挂交互 Lineup Wall／声音与摘要／设置页，并带 `/usr/bin/curl` 胶水。约 24 分钟后该路线被否，常驻服务按用户指示停掉。
- 修复：#379（`381a4fd`，2026-11-08 18:45）撤回 `WKWebView`／内联 HTML／`/usr/bin/curl` 胶水，抽出 `docs/ORIGINAL-UI-SPEC.md`，并在 `scripts/check-rust-migration.py` 加入静态反胶水门禁（`crates/**/*.rs` 出现 `WKWebView`、`loadHTMLString`、`WebKit` 或 `/usr/bin/curl` 即失败）。
- Done right: 桌面窗口走舰队正本 MSIME——纯 Rust 内核 + `sonori-host-api` C ABI + `platforms/macos` 原生 AppKit／SwiftUI；「先能点」不能成为再引入 WebView／HTML／curl 胶水的理由。门禁：`python3 scripts/check-rust-migration.py`。
- Seen 1x (2026-11-08)

### UI 宿主栈未按舰队正本定稿前，不要继续打磨即将清退的实验层
- 出事：#379 撕掉 WebView 后仍排队 `gpui-kit` A–F；2026-11-09 凌晨完成 panorama 6/6 并修 GPUI window-lease 重入（`58d2e87`、`41bef71`），同日 11:15 才 `24b580d` 启动 first-principles 清退，15:00 `44a11b2` 删除约 22.4k 行 GPUI（`crates/sonori-ui`）。凌晨打磨在几小时后整层作废。
- 修复：`44a11b2` 及后续 Slice F–H（至 `11570c6`）建立 MSIME：`sonori-host-api` C ABI + `platforms/macos` AppKit／SwiftUI；`docs/DECISIONS.md` 2026-11-09 条写明不保留 GPUI 兼容。
- Done right: 换 UI 宿主前先对照舰队正本（msime／kotone／koe）做 first-principles 决策并写入 DECISIONS；定稿前停写实验层的视觉／重入修补，避免同日「打磨完再整层清退」。
- Seen 1x (2026-11-09)

### 服务商行的「已连接」只是上次测试的结果，选它的音色前先重新测试
- 出事：2026-11-06 给 ZCode 选 OpenAI marin 时，设置 › 声音与摘要的 OpenAI 行显示「已连接 · 上次测试 10月20日」，代理据此告诉用户不用填密钥。用户授权装 Hook 后，第一条真实回报就报 `synthesis.credentials`，重新测试显示「服务商拒绝请求」。这 17 天日常 App 没调用过 OpenAI；没开备用声音时，这类失败整条无声。
- 修复：本 PR 只做记录。本机 ZCode 与 Grok Bot 平台打开「允许备用声音」，OpenAI 被拒时改由 Edge Nanami 播出；新密钥由用户自己换。
- Done right: 把某服务商的音色交给用户、或拿它做验收之前，先看最近的 `Playback` 日志里有没有该服务商的 `played`；没有就点该行「重新测试」（用真实凭据须经用户授权）。状态标签不能证明密钥现在可用。
- Seen 1x (2026-11-06)

### 按语言调整摘要长度时，提示词示例、校验与重写必须一起收紧
- 出事：用户 2026-10-25 喜欢日语音色，但认为摘要太长；旧日语简短规则为三到五句、450 字上限，示例却有七句。
- 修复：#356 仅将日语简短形态改为两三句、目标 80–120 字、最多 160 字，同步示例、解码和一次重写；其他形态保留。
- Done right: ShortSummaryTests 与 ReportTextTests 先复现 161 字和四句被直接接受，再验证拒绝、重写与再次不合规拒绝；离线测试不能替代真实模型的内容取舍和人耳听感。
- Seen 1x (2026-10-25)

### 语言识别的第一名不是模型输出语言的事实，专名较多的短摘要要做链路回归
- 出事：#349 排查 #346 的 languageMismatch 时，合法日语「GitHub Actions、CI、PR、API、Swift、Codex の設定を更新しました。」被系统识别为 en，含版本号的短句被识别为 ca；解码和播放两处都直接拒绝。原真机摘要未留存，不能把复现当作那条历史回报的归因。
- 修复：本 PR 两处共用 TextLanguageCheck，有平假名时去掉识别副本里的专名与版本号后复判，正文不变；不强制目标语言，并保留非日语拒绝及不含正文的诊断。
- Done right: ReadingPlaybackTests.testJapaneseSummaryWithProductNamesReachesJapaneseVoice 在旧代码出现 6 处失败，修后确认未改写的摘要到达合成器；同时检查真正中文／英文仍拒绝。记录模拟输出和真实模型输出的证据边界。
- Seen 1x (2026-10-23)

### 试听前先查默认输出设备
- 出事：2026-10-23 Antigravity 试听两轮，用户一条都没听到；代理先归因于开场被队列顶掉和 Gemini 限流，后来才查到 Mac 的默认声音输出是 AirPlay（音量 25、未静音），Sonori 的播报都送去了那台设备，Studio Display 扬声器只放系统提示音。用户手动切回扬声器后重跑。
- 修复：本 PR 记下这条；输出设备和音量属于系统设置，代理只读不改。
- Done right: 请用户试听前，先只读核对 `system_profiler SPAudioDataType` 里 `Default Output Device: Yes` 的设备和 `osascript -e 'get volume settings'`；设备不是用户在用的那台、静音或音量很低时，先请用户切换再发。用户说没听到时也先查这两项，再查队列和合成。
- Seen 1x (2026-10-23)

### 不播的回报要让用户听到没播和原因，并在日志里留原因代码
- 出事：2026-10-23 Antigravity 第二次试听，日语音色、日语朗读的 Loyal Knight 有一条完成回报被标成失败、没出声；摘要或翻译失败、正文不是日语都走这条静默路径，原因不进系统日志，事后分不出是哪一种。新平台的默认设置还会配出朗读语言与音色对不上的组合，每条回报都静默拒播，界面上也没有提示。
- 修复：本 PR 拒播时用该说话者自己的音色念一句「〈说话者〉的回报没有播出」和原因类别，再照常标失败；播放终态和钩子收下、去重、拒收都按原因代码写系统日志（类别 `Playback`、`Hook`），只记代码、平台和报告键，不记正文；新平台默认朗读语言不被建议音色接受时改为「跟随音色」，平台默认页显示不兼容提示。
- Done right: 新增拒播或丢弃路径时，同时给用户一个能感知的信号（听得到或看得到）和一条不含正文的原因代码；回归测试断言实际念了什么，不只断言状态。
- Seen 1x (2026-10-23)

### 接第三方 Hook 时，路径和字段以随附程序实际发出的为准，文档示例只算线索
- 出事：2026-10-22 #334 按 Antigravity Hooks 文档与 App 随附的会话记录说明写解码器，只收 `transcript.jsonl`；App 2.25.0 的 `BuildHookArgsCommon` 实际填 `transcript_full.jsonl`（`GetFullTranscriptPath`），真机每次 PreInvocation／Stop 都被 422 拒收，0.12.0 发布后用户才发现「不生效」（#341）。
- 修复：#342 让拒收写明原因、日志记载荷顶层字段名；一轮真实对话读出 `transcriptNotLog` 后，本 PR 两种日志名都收、都读同目录精简版，回归测试用真实回合的键集合。
- Done right: 新接入先让接收端对拒收和「收下但没回报」留下不含值的原因代码，装上后跑一轮真实回合再算接入完成；不能读真实载荷时，从随附二进制的函数表和调用点（pclntab 函数名 + `llvm-objdump`）找字段从哪来。
- Seen 1x (2026-10-23)

### 判断 Hook 有没有被调用，不靠 ps 轮询短命子进程
- 出事：2026-10-23 诊断 #341 时用 ps 轮询找 Antigravity 派生的 `sonori-hook.sh`，几十毫秒就退出的子进程全被漏掉，一度误判 Antigravity 没跑钩子。
- 修复：改用 libproc 每毫秒列子进程（`proc_listchildpids` + `KERN_PROCARGS2`）后，每轮都看到 PreInvocation／Stop 调用；接收端日志随 #342 补上。
- Done right: 先看接收端证据（状态、系统日志、HTTP 状态码）；要看调用方时用不会漏掉短命进程的手段，轮询抽样「没看到」不当证据。
- Seen 1x (2026-10-23)

### 检查入口自己清掉开发凭据变量，不靠调用者记得 `env -u`
- 出事：2026-10-22 #334 和 #332 验收时，代理 shell 经本仓库的 direnv 继承了 `SONORI_DEVELOPMENT_CREDENTIALS=1` 和 `XAI_API_KEY`；DEBUG 测试构建按环境选了开发凭据，`CloudPlaybackTests.testReleaseDefaultCredentialsIgnoreEnvironmentWithoutDevelopmentBundle` 失败，`scripts/check` 返回 1。两个会话都要手动 `env -u` 重跑，检查也违反了「验收不加载开发凭据」。
- 修复：本 PR 的 `scripts/check` 在所有步骤前去掉 `SONORI_DEVELOPMENT_CREDENTIALS` 和名字以 `_API_KEY` 结尾的变量；`scripts/test-check.py` 用桩工具确认每一步都看不到它们（改动前三个变量名全部漏进去）。
- Done right: 检查对环境的前提写进入口脚本，不写成给调用者的提醒；以后新增从环境读的凭据，名字沿用 `*_API_KEY`，否则同时改 `scripts/check`。只跑部分测试（`swift test --filter`）时也照入口先去掉这些变量：2026-10-23 代理绕过入口直接跑，同一条测试又失败。
- Seen 2x (2026-10-22, 2026-10-23)

### 给模型的提示词先写清给谁、要达到什么，再写防错规则；只堆「不许」会把输出压成最短的安全答案
- 出事：摘要提示词由历次事故补丁堆成（不编造、区分计划与验收、测试用途不等于成功），「给耳朵听」只剩一句「可直接朗读」，简短形态写死「两到三句、约 100 字」并只按「做了什么／结果／要不要处理」汇报：问答和调研类回复的内容被压没，路径和标识符照念；自我介绍还念「使用〈人设〉人设」。用户 2026-10-22 指出播报像 AI 腔、太短。
- 修复：本 PR 按 Gemini 3 提示词指南分段写角色、材料、梳理（结论／要点／风险／待办）、形态、口语写法、事实规则、改写示例和输出；简短上限 150 → 300 字，缓存键升到 v5；自我介绍只报说话者名。
- Done right: 改摘要提示词时先写听众和目标，长度同时用句数和字数说明，上限给目标留余量（超限会回退念全文）；新防错规则只加进事实段，不挤掉目标和写法；真实模型的听感列入 HANDOFF 用户验收。
- Seen 1x (2026-10-22)

### 面板的标题、卡片一句话和 AX 值要从同一个状态值推导，不能各看各的字段
- 出事：#305–#308。`headline` 只看 `isPaused && pending > 0`，卡片 `restingText` 看另一组参数，AX 值只看 `player.phase`：队列为空时按「暂停」面板仍写「安静，等下一条回报」，播放失败时标题仍「安静」、没有原因也没有动作，勿扰中 VoiceOver 读「等待朗读」。#236 加「已暂停」时只补了有待播的那一支。2026-10-22 走查发现。
- 修复：本 PR 的 `PanelStatus.resolve` 一处推导标题、卡片、AX 值与「重试」，`MuteControl` 让按钮的可见文案就是按下去的动作。
- Done right: 面板新增或改状态时只改 `PanelStatus`，并在 `MenuBarShellTests` 为标题、卡片、AX 值各加一条断言；按钮文案随状态变时，可见文案与 AX 标签同源。
- Seen 1x (2026-10-22)

### 不持久化的数据为空时，空状态要读接入状态，不能把「没数据」当「没设置」
- 出事：回报只在内存（重启清空），菜单栏面板却用「有没有回报」决定空状态，于是装好 Hook 的 Mac 每次启动都显示「安装平台 Hook」加「设置平台…」；用户 2026-10-22 截图反问「明明已经设置好了为什么还要我设置」。#249 统一了阵容、设置页的接入状态来源，漏了这个空状态。
- 修复：本 PR `MenuEmptyState.resolve` 按 `PlatformLink` 分支：没有任何接入才提示安装，已接入则写「已接入 Claude Code」和「查看平台…」。
- Done right: 新增或修改空状态时，先问「这份数据重启后还在吗」；不在的话，空状态必须从模型里能回答「设置过没有」的那个值（`PlatformLink`）分支，并给每个分支写一条文案测试。
- Seen 1x (2026-10-22)

### 菜单栏面板的键盘焦点只能在真实 MenuBarExtra 弹窗上验，`defaultFocus` 和隔离窗口的 AX 焦点都不算证据
- 出事：#303 第一版把 `defaultFocus` 指向空状态视图，想让面板打开时焦点不落在「暂停」；隔离 QA 窗口里看着像改了，真实弹窗截图仍有焦点环，按空格会暂停播放。MenuBarExtra 的窗口不认 `defaultFocus`，总把焦点给布局里第一个可聚焦视图。
- 修复：本 PR 把标题行设为第一个可聚焦视图并 `focusEffectDisabled()`，在隔离窗口核对 AX 焦点、空格无动作、Tab 到「暂停」，再点真实菜单栏图标截弹窗看环。
- Done right: 改面板焦点时按这三项加真实弹窗截图验收；只在隔离窗口验过的，PR 里写明真实弹窗没验。
- Seen 1x (2026-10-22)

### 界面里写「跟随默认」时，必须写明跟随的是谁，并且数据模型要能回答这个问题
- 出事：#244，阵容行写「跟随默认音色」，实际来源有平台说话者的自选、自动错开、设置页默认三种；用户改设置页默认不生效，还以为是 bug。#238 同源：一个 `overridesDefaults` 布尔把所有字段一起固化。
- 修复：#238／#244 的 PR 给解析结果附带 `VoiceSource`，按字段记录覆盖，文案直接拼来源。
- Done right: 新增任何「跟随／覆盖」设置时，解析函数同时返回来源枚举，界面文案用它拼，测试锁住每种来源的措辞。
- Seen 1x (2026-10-20)

### 常驻 App 的「什么都不响」状态必须在菜单栏一眼可见，默认值不能是静音
- 出事：#236，`paused` 默认 true 并持久化，装新版后回报悄悄积压 10 条；只有阵容窗口角落有一行「队列已暂停」，用户在菜单栏和面板里看不出来。隔离验收每轮都显式 `paused = false`，所以从没碰到。
- 修复：#236 的 PR 把默认改为不暂停、重启不保留暂停，菜单栏与面板加「已暂停」状态。
- Done right: 新增会让播报停下的开关（暂停、勿扰、静音、静音项目）时，一并在 `MenuBarState` 和面板卡片加对应状态文案与解除入口，并写一个「空状态收到第一条就播」的测试。
- Seen 1x (2026-10-20)

### 打包脚本新增要复制的产物时，同一个 PR 里更新 registration 测试的假产物目录
- 出事：#231 让 `build-app.sh` 多复制一个 `Sonori_SonoriCore.bundle`，`scripts/test-app-registration.py` 的假 `products/` 只建了 App 资源包，合并后 main 上 `scripts/check` 的 6 个 BuildHookTests 一直红，到里程碑 ② 跑 check 才发现。
- 修复：里程碑 ② 的 PR 在 fixture 里补建 `Sonori_SonoriCore.bundle`。
- Done right: 改 `build-app.sh` 复制清单时顺手 `grep products scripts/test-app-registration.py`；合并前的 check 要在最终提交上跑完整，不只跑 swift test。
- Seen 1x (2026-10-20)

### 构建后接启动，不要用管道末端的退出码判断构建成败
- 出事：2026-10-19 阵容改版（#199）时，`bash scripts/build-app.sh | tail -1 && app-lifecycle.py run` 在构建失败后照样启动了上一次的旧包；这个 QA 实例占住 `qa.lock` 约 20 分钟，还被误当成别的会话的实例，去打扰了另一个会话。
- 修复：先单独构建并检查退出码（或 `set -o pipefail`），通过后再启动；在 #199 里关掉了这个误开的实例，重跑后取得截图与警告计数。
- Done right: `bash scripts/build-app.sh > build.log 2>&1 || { tail build.log; exit 1; }` 再启动；遇到占锁的实例，先用父进程和 `app-lifecycle` 日志里的 pid 核对是不是自己开的。
- Seen 1x (2026-10-19)。已由机制强制：`app-lifecycle.py run` 发现 dist 里的 App 比 `Sources/`、`Package.*` 旧时拒绝启动并提示先构建；QA 实例到期或启动者消失时自己退出（#201），已交付工作区由 xw-tooling `reap` 自动回收。

### 验收工具的授权绑在什么标识上，隔离副本就不能每次换这个标识
- 出事：2026-10-19 修设置输入框（#193、#195）时，`app-lifecycle.py run` 每次把 QA bundle ID 设为 `com.sonori.agentvoice.qa.<会话>`，电脑操作授权随之失效、同轮重复申请也不再弹窗，#195 合并前没能目视验收。
- 修复：本 PR 固定为 `com.sonori.agentvoice.qa`；数据隔离本来由进程内 `SonoriUISmoke-<UUID>` 偏好域和临时收件箱承担，不依赖 bundle ID；会话根目录加 `qa.lock`，子进程继承，第二个 QA 实例被拒绝。
- Done right: 改隔离机制前先查清每一层隔离实际由谁承担，只换不承担隔离的那层。
- Seen 1x (2026-10-19)

### 验证工作要和剩余风险成正比，交给用户的手动项先查已有证据
- 出事：2026-10-16 用户叫停无收益测试（#143 的 24 小时压缩门禁以 not planned 关闭）；2026-10-17～18 为 50 MiB 门槛反复跑一小时常驻，#166 最终取消该门槛；2026-10-19 Claude 把整机断网测试照抄进给用户的 15 分钟清单，用户反问才发现已有离线补收和单进程断网证据，只剩很小差别。
- 修复：本 PR 把 HANDOFF 的 #9 剩余项改为唯一的「用户验收清单」，每项写防什么、已有证据、为什么必须人做、时间；断网等低剩余风险项转入已知限制；AGENTS「工作节奏」新增对应硬规则。
- Done right: 给用户列手动步骤前，逐项查已有自动化和真实证据，只留人耳听感、真实钥匙串这类只有人能做的项，其余写进已知限制。
- Seen 3x (2026-10-16, 2026-10-18, 2026-10-19)；已升为 AGENTS.md「工作节奏」硬规则。

### AX 回归先验证观测面，不假设 SwiftUI 行容器标识会透出
- 出事：历史键盘 smoke 用报告行 identifier 判行存在，但 List/合并无障碍元素不保证透出该 ID，导致过滤与清空结果不能归因于产品。
- 修复：诊断改读 AX rows，观测不到记 unavailable；随后发现合成快捷键也与实际输入不一致，撤回新增自动检查。保留外部同路径修复前后操作，旧模拟结果不冒充产品红例。
- Done right: 本轮 QA使用相同外部逐键操作验证修改前后行为。
- Seen 1x (2026-10-18)

### 读屏验收要按下控件再读回状态，标签齐全不代表能操作
- 出事：#168 走查前，阵容与设置的 AX 标签都在，但 Form 折叠组和平台开关收到 AXPress 返回成功却不变化，List 行里悬停才出现的试听按钮不在 AX 树里；读屏用户换不了音色、关不了来源。
- 修复：#168 用 `SonoriDisclosure` 和开关的辅助功能动作走同一状态，行操作挂到行的辅助功能动作；`VoiceOverPathTests` 经系统 AX 接口按下后读回结果。
- Done right: 先用 AXUIElement 对自己的测试窗口执行 AXPress，确认值或子元素真的改变，再判断读屏能否完成任务。
- Seen 1x (2026-10-19)

### 键盘验收要走到输入改变目标内容，不能止于开窗或文本框存在
- 出事：#9 的历史工具栏在普通 Tab 路径不可达；本轮只补快捷键可打开弹层，仍不足以证明输入进入历史搜索。
- 修复：补历史快捷键与打开后的焦点迁移，以外部逐键操作确认筛选、清空、选择正文和关闭；最终结果见本轮 QA。
- Done right: 审查与键盘 QA分开记录 native 行为、外部 AX 和 VoiceOver 听觉导航，不把 AX 树存在算完整读屏通过。
- Seen 1x (2026-10-18)

### 超时返回不等于钥匙串读取已停止
- 出事：首版普通读取占住共享写队列；再审发现旧 ACL 二次读取仍有同类问题，且排队修复在读取超时后仍会迟到删除/重建。
- 修复：普通与复核读取均在写队列外限时运行；排队修复用原子 ticket 撤回过期工作，并用跨 store 写入版本阻止旧结果覆盖新状态。已经开始的系统修改等待真实结果，超过五秒显示等待提示。
- Done right: 本轮凭据红绿回归验证二次读堵塞、排队过期、实际修改越过期限、跨实例保存/删除及等待状态，不只测普通 needsRepair=false 读取。
- Seen 2x (2026-10-17, 2026-10-18)

### 异步保存期间要隔离依赖凭据的实时使用
- 出事：PR #162 首版更新摘要主密钥后才等待备用密钥，期间旧服务配置仍可和新密钥一起用于请求；语音保存期间，新来的朗读会立即因 `inProgress` 失败。两项均在审查时发现，尚未合并。
- 修复：摘要读取等待配置操作结束，并校验等待期间配置版本；朗读等待同服务商写入的最终结果，取消等待的请求及时退出。
- Done right: `CredentialMutationTests.testSummaryReadCannotObserveHalfAppliedKeyChange`、`testSynthesisWaitsForPendingVoiceSaveAndUsesConfirmedKey`、`testTimedOutOldVoiceReadWaitsForSupersedingSave` 注入阻塞与晚到结果，核对最终可用密钥；真实钥匙串升级留后续验收。
- Seen 1x (2026-10-17)

### 统计读取不能提前提交写入合并窗口
- 出事：#159 本轮首版统计以 `draining: true` 查询冷热计数，打开历史页后每次状态刷新都会提前提交待写代，破坏原来的两秒写入合并；在本分支复查时发现，尚未提交或合并。
- 修复：统计在写入器队列把已存计数与待写热区、逐出记录合并；重播冷行先扣除重叠，不为读统计写盘。
- Done right: `HistoryCountsTests.testCountsIncludePendingEvictionAndReplayWithoutFlushingCoalescedWrites` 在首版有计数提交断言失败，修后通过；同时验证待写逐出与重播前后计数和实际落盘一致。
- Seen 1x (2026-10-17)

### DispatchQueue.sync 不保证离开调用线程，跨线程要求要用 async 提交再等待
- 出事：#136 初版 `BackgroundInboxWriter.commitNow` 用 `queue.sync` 实现同步提交，提交跑回 MainActor，`testDefaultWriterCommitsOffTheMainActor` 先失败。这是 GCD 文档写明的行为（`sync` 「invokes the block on the current thread when possible」），不是某台机器或某个 macOS 版本的特有现象。
- 修复：先改为 `queue.async` + 信号量等待；图灵审查指出裸信号量不传递等待方 QoS（主线程等 `.utility` 队列会优先级反转），PR #147 后续提交改为 `DispatchWorkItem` 提交后 `wait()`，且只有退出、睡眠、同步模式与启动迁移才等待，合并窗口改为异步提交。
- Done right: `InboxWriterTests.testDefaultWriterCommitsOffTheMainActor` 先断言 `commitCount > 0` 再断言提交线程非主线程；对线程身份有要求的代码只依赖 `sync` 的互斥与顺序，不依赖它的线程；需要等待时等 `DispatchWorkItem`，不用裸信号量。
- Seen 1x (2026-10-16)

### 「不在主线程执行」不等于「主线程不等待」，验收测试要能在改动前失败
- 出事：PR #147 首版把编码移到写入器线程，但协作模式合并窗口到点仍在主线程调等待式 `flush()`，MainActor 被占时长与改动前相同；验收测试 `testUpdateReturnsWhileInjectedWriterIsBlocked` 放到改动前代码也会通过，没测出这一点（图灵审查第 1 项）。
- 修复：PR #147 后续提交让合并窗口在写入器队列异步提交、失败回主线程写 `persistFailure`；新增 `testCoalescingWindowCommitsWithoutBlockingTheMainThread`（注入阻塞写入器，断言放行前主线程仍能继续 `update`、放行后磁盘读回最新状态）。
- Done right: 声称「主线程不被阻塞」时，测试注入会阻塞的依赖并在阻塞期间断言主线程仍在推进；先用一行回退确认它在旧代码上失败。
- Seen 1x (2026-10-16)

### 读失败不等于读完，「0 行」也要分清不存在与没变化
- 出事：PR #152 首版历史分页用 `try?` 读冷区，一行缺正文抛 `missingBody` 就被当成扫完，之后的旧历史静默消失；`markRead` 走冷区时把 `updateColdReports` 返回 0 当成功，不存在的 ID 不再抛 `missingReport`；合并窗口累加的逐出记录在报告重播回内存后未清除，过期时仍按旧值写成冷行（审阅指出）。PR #153 首版 `cleanUpSessions` 在冷区 `latestReceivedAt` 查询失败时用 `(try? result.get()) ?? [:]` 把读失败当成冷区无回报（且 `latestReceivedAt` 未校验 `sqlite3_step` 错误码），误删仍有冷区回报的会话档案。
- 修复：PR #152 后续提交：分页页带失败状态并可重试、缺正文行跳过计数；`updateColdReports` 区分匹配数与改动数；提交时清掉已回到快照的暂存逐出。PR #153 后续提交：`latestReceivedAt` 改走 `rows` 抛出 `sqlite3_step` 错误，冷区查询失败时跳过本轮清理并记录 `persistFailure`、下轮重试，不吞掉 `applySessionCleanup`/`recordRemovedProfiles` 错误。
- Done right: `TieredRetentionTests` 三条新测试（缺正文冷行后仍能翻页、SQLite 上 `markRead` 未知 ID 抛错、同窗口重播后过期不入冷区）与 `SessionLifecycleTests.testColdZoneQueryFailureSkipsProfileDeletionAndRetriesAfterRecovery` 在改动前都是断言失败；分页、存储调用的「空结果」先问清是没有、没变还是读失败。
- Seen 1x (2026-10-16)

### UI 验收中的状态变化必须核对存储动作与实际输出
- 出事：历史详情 A+C 验收草稿把 enqueue 推断为清除生成内容；实际只更新队列与播放状态，导致草稿错误归因。
- 修复：本次 PR 修正文档；清除生成内容的是 prepared(result: nil)，不声称已实测该分支。
- Done right: 核对 InboxStore.enqueue/prepared 和 replay-ax.txt，记录重播后摘要与对照仍保留。
- Seen 1x (2026-10-16)

- **Parsers of third-party tool data must skip unknown record types; only an unparseable complete line is bad data.** — Cursor added a role-less `{"type":"turn_ended"}` tail to every transcript; requiring `role` on every row threw `malformed` and marked the whole Cursor platform 「出错」. — commit b728390 (`CursorSource.parse`, `testTurnEndedTailIsToleratedAndEndsTurn`); Helios 2026-10-13, 13/13 transcripts affected. — Seen 1×.
- **When a watched external file vanishes, look where the tool moves it (archive dir, same name) before failing, and treat "gone" as ended, not error.** — Codex moves finished rollouts into `~/.codex/archived_sessions/`; Sonori kept 5 connections permanently `.failed`. — commit b728390 (`SourceRoots.archivedCodexTranscript`, `testCodexTranscriptMovedToArchiveIsFollowedAndMissingOneEnds`). — Seen 1×.
- **Aggregate status must not let one failing item paint the whole group as failed; show "connected · N issues".** — 1 bad file among 208 Codex connections turned the platform red and hid the real cause. — commit b728390 (`PlatformHealth`). — Seen 1×.
- **Surface the error type (not paths/content) in user-facing failure text.** — The generic 「来源暂不可用…」 hid `malformed` vs ENOENT; diagnosis needed reading the inbox and files by hand. — commit b728390 (`AppModel.errorKind`). — Seen 1×.
- **New sources are off by default, and migration must never silently turn one on; gate scanning, reading and speech on an explicit opt-in.** — PR #67 added Grok Build under the "enabled unless disabled" default, so the upgrade auto-attached 94 sessions the user never asked for. Inferring "enabled" from existing connections would have kept that mistake. — `SourceKind.legacy` + `SourcePreferences.enabledSources`, `SourceOptInTests`, `testOptInPlatformIsNotPolledUntilEnabled` (this PR); Helios inbox 2026-10-13 had 94 grok-build connections. — Seen 1×.
- **Window chrome comes from the system: put titles in `navigationTitle`/`navigationSubtitle`, search and actions in the toolbar, set one toolbar style for every window, and verify alignment on a pixel-level screenshot.** — The lineup drew its own search band under the toolbar, the Settings scene kept the default preference toolbar style (title row + separate toolbar row), and `.toolbar(removing: .sidebarToggle)` sat on the split view instead of the sidebar column, so the toggle stayed. The top bars and divider lines did not line up. — this PR (`LineupWall`, `ShellSettingsView`, `SettingsWindowView.configure`); before/after screenshots compared at pixel level (divider y=104 px in both lineup columns, 56 px in both Settings columns). — Seen 1×.

- **When fixing a visual problem, fix the style; never remove a feature the user did not ask to remove.** — PR #70 hid the sidebar toggle in both windows because the lineup's toggle had a grey plate; the user relies on the sidebar (voices, speakers) and wanted the button kept. The real cause was the window-wide `.buttonStyle(RegularButtonStyle())` (`.bordered`) leaking into the system toolbar toggle. Scoping that style to the columns restored the native, plate-free toggle. — this PR (`LineupWall`, `ShellSettingsView`). — Seen 1×.

- **Before every release, walk the install as a stranger: no Yobiru, no Grok Bot, no 1Password/op/direnv, no tailscale, no personal paths, only their own API key (or none) — and confirm the App opens, onboards and speaks.** — The v0.3.0 review found first-run blocked without an existing agent session, 1Password wording and env-only Grok keys compiled into the shipping binary, and an Apple Development–signed, un-notarized bundle Gatekeeper rejects; none of it showed on the developer's own Mac. — this PR (`OnboardingSourceStatus`, `#if DEBUG || SONORI_DEVELOPMENT`, `scripts/test-package-distribution.sh`); `spctl` on dist/Sonori.app: rejected. — Seen 1×.


- **When introducing a storage envelope, migration tests must compare the reopened domain snapshot as well as the disk commit, not assume report arrays remain at the JSON root.** — The first SONORI-LITE-1 test run crashed on the old top-level `agents`/`reports` assumption after v4 added a manifest; reopening now verifies bodies and state together, with explicit missing-body and failed-commit tests. — `LineupTests`, `LiteStorageTests`, QA, 2026-10-14. — Seen 1×.

- **For toolbar search failures, trace event delivery, command invocation and native field-editor focus separately; assert the real first responder after a programmatic window switch.** — In PR #82, replacing only the toolbar field or only routing the menu did not pass; a window-scoped action plus native search field did. A later local event consumer also hid delivery from the earlier smoke observer, so observation order must preserve failure classification. — QA, smoke PID 44788 48/48 and CUA input/clear/inspector checks. — Seen 1×.

- **Removing an extra application must preserve the user’s required reception, hooks and summary workflow; remove the session dashboard only when that is the unwanted surface.** — The 2026-10-14 correction distinguished VibeBuddy UI removal from the completion-reception capability that Sonori must keep. — tracked request `efe103d29e705b7e`; native hook acceptance. — First recorded here; historical frequency not counted.

- **Retiring a source requires removing its installer target, decoder, fallback identity and platform presentation together; retain a negative regression that rejects retired IDs.** — Claude removal in PR #90 also removed the implicit source fallback. A payload cannot revive the retired source by carrying another platform’s fields. Existing user data and real hook configuration remain outside this code-only retirement. — tracked request `e5a99881a4b3b21f`; QA. — Seen 1×.

- **A real CLI event with a synthetic local model proves the event contract, not model quality; a missing-key failure in the actual preparation path proves summary triggering, not summary success.** — PR #90 validates each boundary separately and reports the blocked OpenCode plugin startup instead of counting its standalone CLI response as plugin acceptance. — QA. — Seen 1×.

- **先核对已安装 CLI 主版本，再用当前原生事件验证插件；不能把旧版本的加载失败当成当前根因。** — OpenCode 已从上轮 1.18.34 变为 2.0.28，先发现 managed service 端口冲突，再确认 V1 入口不兼容；V2 完成事件闭环通过，旧版本超时仍明确未复验。 — 本轮证据。 — Seen 1×。
- **把取消与错误分开，备用只在主服务失败后串行启动；手动重试不能命中失败缓存。** — Qwen/Gemini 路由同时约束费用、手选服务与取消语义；测试核对最大并发为 1 和重试顺序。 — SummaryRoutingTests、QA。 — Seen 1×。

### Verification isolation owns cleanup as well as data
- The 2026-10-15 audit found 41 inactive scratch directories and 149 preference files; PID isolation had no terminal cleanup. Real replay and delayed inspection showed that clearing a defaults domain can leave or recreate an empty plist on disk. Exact introducing commit is unknown.
- Fix: `58199e5` introduces marked UUID sessions; follow-up corrects duplicate lease acquisition and preserves all prior isolated flags before merge. PR and exact-head native results are recorded in the delivery evidence.
- Done right: reuse `VerificationSession.storeLease` for its default directory; `VerificationSessionTests` cover cleanup, active locks, abandoned recovery and marker refusal. `VerificationRuntimeTests` preserve every verification flag. `VerificationDefaults` keeps all verification settings in memory; no persistent defaults file is created. `test-verification-lifecycle.py` checks actual App startup, SIGTERM, hard-interruption recovery, and absence of the physical preference file; a successful domain-reset call alone is insufficient. Native reports match the session UUID as well as PID, so retained reports cannot satisfy a later run after PID reuse. Caller data directories and smoke reports remain outside cleanup ownership.
- Seen 1x (2026-10-15); patch-review corrections are the same event, not independent recurrences.

### Attempt every independent teardown and retain the first failure
- The old `finish-app-registration.py` stopped after the first unregister failure and skipped the next output; exact introducing commit is unknown.
- Fix: `58199e5` retains the first exception and continues independent unregister commands.
- Done right: `test_first_unregister_failure_still_attempts_next_and_retains_first_error` failed before the fix and passes afterward; final cleanup status remains nonzero on failure.
- Seen 1x (2026-10-15).


### 菜单栏播放计数直接取播放队列，未读状态留在历史
- PR #82 引入菜单栏未读数，历史补收默认未读且播放与已读独立；2026-10-15 用户截图达到 2,000，看起来像要播放两千条，实际队列仅 10 条。
- Fix: 本轮菜单栏改用 `PlaybackController.pendingCount`，历史新增全部已读操作；提交与验证见 QA。
- Done right: `testMenuCountTracksPlaybackQueueInsteadOfUnreadHistory` 用 2,000 条未读复现旧实现的 4 个失败，再验证排队、已读及清空后的数字；活跃播放测试覆盖排除当前项，批量已读测试覆盖最近 50 条之外、跨说话者、持久化与播放内容保留。
- Seen 1x (2026-10-15).


### 验收入口必须拥有包的注册与回收，构建结束时注销不等于验收结束
- 2026-10-15 用户再次发现同名 App；此前 #65 只注销当前工作区构建输出，验收重新启动会注册，临时包和已移除工作区的入口仍在；另外有同名手机模拟器入口。不能仅凭构建钩子成功宣称去重完成。
- Fix: 本 PR `scripts/app-lifecycle.py` 统一隔离启动、按锁回收与显式安装；安装备份压缩，公共入口迁移到同一脚本。具体提交由 PR 历史定位，验证见 QA。
- Done right: 审阅补上另一标准位置拒绝、路径别名规范化、独立清理包含进程查询失败、报告绑定新 domain/PID 并拒绝 failed；均有先失败后通过的回归。`EntryContractTests` 对主线旧入口失败、对新入口通过；生命周期测试覆盖活跃锁、未归属目录、失败重试、安装拒绝及回退；原生验收先登记真实 QA 包，再核对退出／强杀恢复后的注册表和文件。按 [magpie](https://github.com/yetone/magpie/blob/main/LESSONS.md) 的规则、原因、证据、Seen 记录，并参考 [pstack correct](https://github.com/cursor/plugins/blob/main/pstack/skills/correct/SKILL.md) 将教训落实到工具和检查。
- Seen 1x (2026-10-15，本轮多次复核属于同一事件；不把同日重试计为多次)。


### 多语言音色的目录语言不能充当供应商能力限制
- 2026-10-15 日常 Ara + 日文出现兼容警告：动态目录写死 zh-CN，播放前拒绝日文，试听也按中文；确切引入提交未追溯。
- Fix: 本 PR 对 Grok 按本次朗读目标解析运行时语言，兼容、试听、实际合成一起修，保留存量绑定。
- Done right: Ara 中文旧绑定 + 日文的四场景回归先出现 14 个断言失败、修后通过；HTTP 校验 ara/ja，另验中文误译仍被拦。
- Seen 1x (2026-10-15；本次诊断与修复计同一事件)。
### 新来源必须同时核对上游事件、配置容器和产品启用状态
- 本轮 ZCode / DeepSeek 接入的初次全量测试发现平台枚举断言仍是旧集合；上游 ZCode hooks 使用 hooks.events，DSH parentSession 表示 fork 血缘，不能当作子任务标记。
- Fix: 本 PR 更新平台注册断言，ZCode 安装器按原生 events 容器写入，DSH 用 header.origin == subagent。
- Done right: 新增来源默认关闭/启用/关闭/重启去重测试、安装器容器及未知字段保留测试、DSH 完成与取消/子任务隔离测试。审阅补获 sessions 注入名、Stop 可续跑和突发丢失：增加真实 Cordis 装载检查、SQLite 最终 anchor 门禁及 8 项突发回归。官方仍是预览版，模拟事件通过不替代真实上游装载。
- Seen 1x (2026-10-15).

### 原生 Picker 的 selection getter 不枚举系统资源
- 真实接入验收打开平台音色菜单后，AX 连续超时；sample 39374 显示 selectedVoice → LineupCatalog.entries → 系统 TextToSpeech 同步等待。
- Fix: 平台页保存音色快照，body 一次计算 selection，菜单逐项读取不重复向系统查询。
- Done right: SourceSettings/ZCodePresentation 回归与原生菜单交互复核；静态可见不等于打开菜单可用。
- Seen 1x (2026-10-15).

### 共享展示快照不能取代保存时的最新可用性复核
- #115 目录统一时，可控 adapter 验证旧快照会接受已移除的系统音色，且没有集中失效规则时各消费者可能长期保留旧目录。
- Fix: `6cb4437` 集中缓存与通知／前台失效；系统选择保存前刷新目录，其他消费者共用刷新后的快照。
- Done right: 60 次枚举收敛为 1 次、旧选择拒绝及两种失效事件均有红绿回归；引导保存和来源分配集成检查通过，原生平台／侧栏／引导实际选择另行验证。
- Seen 1x (2026-10-15；与同日 Picker 修复分开记录缓存与提交校验规则，不计为独立复发)。

### 需要认证不等于需要用户重复输入凭据
- ZCode 初版只提供手动输入，用户指出 zcode-acp 已复用客户端 Key；旧配置与当前客户端实际结构也不同。
- Fix: 新增客户端读取及明确的手动回退，支持旧/新 provider 配置，查无 Key 不暗中用已保存 Key 冒充客户端成功。
- Done right: ZCodeClientKeyTests 覆盖区域/禁用/多 Key/伪装域名/迁移后旧 Key 不复活；provider 条目为空不能推断客户端没有登录凭据；续查 credentials.json 与官方请求期换证后，真实 OAuth→短期项目令牌→额度查询成功。实现测试覆盖解密、账号/区域/项目匹配、过期令牌及查询中退出。真实播放另核对 tier=milestone 和 actualVoice，cue 的 played 不算正文朗读。
- Seen 1x (2026-10-15).

### 退役来源同时检查清理与验收入口
- 2026-10-15 审阅发现 Gemini 来源移除后旧 hook 无法卸载，验收仍按四来源计数。
- Fix: 保留卸载专用兼容目标，修正三个来源的落盘断言。
- Done right: 对退役来源检查安装拒绝、旧配置清理和端到端验收数量；fixture 回归先失败后通过，隔离原生验收通过。
- Seen 1x (2026-10-15)。

### 语义保真不能靠成功词表冒充验证
- 2026-10-15 用户提供“测试用途被摘要为成功结果”的 Gemini 反例，并指出词表式守卫缺少结构依据；通用禁止编造提示也没有明确只有用途时如何表达。
- Fix: 本补丁加强通用／日语提示的用途与结果区分，撤掉本轮未提交的词表守卫，保留源文和上下文分离。
- Done right: 请求契约回归对旧提示先失败、修后通过；真实输出仍能通过格式检查的事实单独记录，不把离线测试当作线上模型保真通过。
- Seen 1x (2026-10-15，本轮方案修订计同一事件)。

### 文件创建时间不是旧会话中每条新答复的发生时间
- 2026-10-15 E2E 复核发现 Cursor 恢复会话的新答复沿用旧创建时间；旧回退位于 CursorSource，确切引入提交未追溯。Grok Build UUIDv4 同样没有来源时间，正常回报被零日期清理。收窄范围时误把轮询活跃时间消费者当作独立优化撤回，`dccdef6` 初审指出会提前降频。
- Fix: `codex/e2e-cursor-time-20261015` 明确未知来源时间与接收时间，衔接保留、重启、排序和旧记录去重；不改写历史时间。
- Done right: 临时转录追加新答复、收件箱落盘重启及最新回报测试先失败后通过；follow-up 补真实 poll 入口的十分钟静止/六小时活跃及到期降频红绿回归，保留标题排序不变。证据见 QA。收窄范围不能漏掉依赖该语义的必要消费者。
- Seen 1x (2026-10-15；同轮诊断及修复计一次)。

### 图标验收核对 Dock 占位比例
- 2026-10-15 用户指出 B 图案缩在灰色底板内；此前只确认图案替换，漏查透明边和实际占位比例。
- Fix: 满幅不透明原稿替换预制圆角图，生成全部尺寸。
- Done right: 资源 alpha 检查、安装包一致性和真实 Dock 截图分别验证；系统缓存未刷新或工具超时不算视觉通过。
- Seen 1x (2026-10-15)。

### 来源停用必须使每个异步恢复点与剩余批次同时失效
- #113 探索发现重启复用基线在等待指纹后未校验代际，停用重开可使下一轮漏读；批量指纹虽最终拒收结果，仍继续读取后续连接。
- Fix: `237532f` 把状态归 FileSourceMonitor，并在基线/尾读后复核；开关变更取消指纹任务。
- Done right: SourceSettingsTests 的重启基线停用重开与批量指纹停用门闩回归分别先失败后通过。
- Seen 1x (2026-10-15)。

### 音频自然结束不等于暂停，异步门闩恢复后必须重新检查
- #114 审阅发现直接按 isPlaying=false 恢复会在结束回调延迟期间重播；单次等待还会漏掉快速重新暂停。
- Fix: 本次 AudioExecution 使用实际暂停恢复标记，门闩循环复核状态与代际。
- Done right: AudioExecutionTests 覆盖回调延迟期间刷新/暂停恢复不重播、解除门闩后立即再暂停。
- Seen 1x (2026-10-15，同轮复核属于同一事件)。

### 已知非完成终态不能误报为格式不支持
- 2026-10-15 正式 App 的 Antigravity unsupported 来自 10 个 reason=8 会话；旧白名单遗漏已定义终态。
- Fix: 补齐已安装 CLI 描述符中的 7–10，允许空 batch 接入，正常答复门禁保持不变。
- Done right: 已知非完成终态 fixture 先有 4 个失败再通过；真实扫描 10 个 unsupported 降为 0，正式 App 两轮真实答复入箱。
- Seen 1x (2026-10-15)。

## 其他维护教训

保留原日期与证据，不增加发生次数；OpenCode 主版本和串行备用两条已在本文件，未重复收录。

### 验收要在用户实际打开的那份安装上做（2026-10-13）
- 用户打开的是 `~/Applications/Sonori.app`，不是仓库里的 `dist/Sonori.app`。获授权安装时经 `app-lifecycle.py` 备份并替换目标包，确认系统里只跑一个日常实例，再在用户那份上截图验收；仅构建或隔离验收不自动安装。
- 窗口是「当前窗口」还是「非当前窗口」，外观会不一样（选中行颜色、工具栏底板）。两种状态都要截图看。

### 性能与播报夹具（2026-10-14）
- CPU 秒使用 `getrusage` 的 timeval；不要把 Apple Silicon 的 Mach 时间 tick 直接除以十亿。唤醒单独读取内核计数，循环数不是唤醒数。
- AppModel 自带订阅收件箱的播放器。测试注入第二个播放器时，先禁用默认播放所有者，避免重复消费队列；当前摘要流程使用 announcement `.all`，legacy `alwaysRead` 会保留旧的关闭摘要语义。

### 状态与保活边界（2026-10-14）
- Amphetamine 5.3.2 的 start 会结束既有会话，end 也影响 Trigger；没有归属 token 时，“先检查无会话”仍有竞争窗口，不能证明可安全释放。用自己持有的系统 assertion ID，不接管外部会话。
- Yobiru `wake_rate` 是每发送者/agent 每小时允许的 now 次数，不是秒数；状态面板必须对照实际实现解释字段。配置、文件存在和 UUID 形状均不证明运行健康。

### 设置标题栏衔接（2026-10-14）
- 规则：NavigationSplitView 设置窗口的接缝要核对整个原生宿主；统一工具栏配合 fullSizeContentView、透明标题栏和明确分隔线样式，保留安全区。
- 原因：只有 `.unified` 时右侧仍有独立底板与横线；只去横线仍留下侧边栏边缘台阶。
- 证据：本轮基线与浅深色真实窗口，最终隔离 PID 86010 烟测 48/48。Seen **1×**：本轮独立定位到这一类布局问题；四页和多次截图不重复计数。

### 清理进度文档须逐项保留独有验收数据
- PR #124 首版 `64c42cd` 只检查 QA 链接和原件未变，漏保留交接页独有的真实性能测量与额度提醒测试数；仅能从 Git 历史找回不等于完成证据整理。
- Fix: PR #124 复审将两组原记录补回 HANDOFF 历史验收区，保留当时版本及未验边界。
- Done right: 除 QA 文件和链接不变，还逐段对照原交接页的测试数、测量值与真实使用结论；独有记录保留在对应 PR 正文或评论中，现行 HANDOFF 只保留当前状态与限制；不能宣称旧验证属于本轮。
- Seen 1x (2026-10-15)。

### 钥匙串读取不能放在主线程，读凭据要有超时和明确的失败提示
- 出事：0.5.0（#154，2026-10-16 14:14 UTC）发布约半小时后报出 #156：安装新构建后打开设置的声音与摘要页或声音侧栏，App 永久卡死。原因是主线程同步调用 `SecItemCopyMatching`，新签名的构建触发 SecurityAgent 钥匙串授权对话框，对话框没上屏，主线程一直等。引入它的具体提交待核实。发布前的验收没有覆盖「替换二进制后首次读钥匙串」这个真实场景。
- 修复：#157（7a25301）`VoiceCredentialStore.read` 改 async，钥匙串读取和 ACL 重建移到工作队列，加 5 秒超时，区分「需要钥匙串授权」和「钥匙串读取超时」；同会话按服务商缓存结果；审查修复 85798fa 把 `TextServiceCredentials.read` 也改成同样做法。#158 补记发布说明。
- Done right: 凡是可能弹系统授权框的调用（钥匙串、TCC 权限）一律离开主线程并设超时；发版验收要包含「用仓库安装入口替换二进制后，第一次打开每个读凭据的界面」，并写进 PR 的真实使用情况。
- Seen 1x (2026-10-16)

### 独立修复不要和没把握过验收的性能实验捆在一个 PR
- 出事：#162（`codex/performance-closeout`，22 个 commit）把 #159–#161 的统计、冷区未读、凭据并发修复和窗口/内存优化放在一起；0.5.0 (6) 真实常驻 61 分钟后内存验收未过（固定基线增长仍超 50 MiB），整条 PR 不能合，已经做完的三项修复被一起卡住。
- 修复：#164（`codex/closeout-159-161`，截至 2026-10-18 待合并）从 #162 抽出 #159–#161 的收尾代码，不带窗口/内存补丁，也不动固定基线和 50 MiB 门槛；平台设置键盘焦点另开 #165。
- Done right：一个 PR 只装一组能一起验收的改动；性能、内存这类结果没把握的实验单独开 PR，修复先合；拆分时不放宽门槛来让旧 PR 过关（#164 做到了）。
- Seen 1x (2026-10-18)

### 写用户配置前的备份名不能只精确到秒
- 出事：Claude Code 安装器首版用秒级时间戳命名 `settings.json` 备份，同一秒内装两次（测试里的幂等重装）第二次写备份撞名失败；同一测试还发现 Foundation 的 JSON 解析接受尾逗号，原「坏 JSON」样例并不坏。
- 修复：本 PR 备份名加随机后缀；坏 JSON 样例改为真正无法解析的截断文本。
- Done right: `ClaudeCodeHookTests` 连装两次只留一份备份，无法解析的设置文件字节不变。
- Seen 1x (2026-10-19)

### 装成日常 App 的包必须用固定证书签名，由安装入口强制
- 出事：同一根因出现 3 次。2026-10-13 开发版每次重建都是 ad hoc 签名，钥匙串反复弹窗（DECISIONS「开发版用固定身份签名」）。2026-10-16 #156 的复现步骤就是 `build-app.sh && app-lifecycle.py install --app dist/Sonori.app --apply`：ad hoc 包换掉日常 App，触发钥匙串授权，主线程卡死。#157 只修了卡死，没堵住 ad hoc 包被安装。2026-10-19 代理照文档的构建命令装了 ad hoc 包，用户被要求输入登录钥匙串密码。
- 修复：本 PR `scripts/app-lifecycle.py` 安装前读候选包的指定要求，`cdhash` 一律拒绝，已安装包是证书签名时也拒绝换签名身份；报错给出正确的构建命令。`scripts/stable-sign-identity.sh` 是唯一的身份解析入口，`build-app.sh`（`SONORI_SIGN_IDENTITY`）和 `build-development-app.sh` 都用它，后者不再静默退回 ad hoc。
- Done right: `test-app-lifecycle.py` 的 `test_ad_hoc_candidate_is_refused_before_mutation` 在旧安装入口上失败（ad hoc 包被装上），修复后通过；本机已安装的 ad hoc 包和 main 的 `dist/Sonori.app` 都被识别为 `cdhash`。
- Seen 3x (2026-10-13, 2026-10-16, 2026-10-19)。已升为 AGENTS「构建与验证」硬规则，由安装入口强制执行。

### 测试进程里的默认凭据存储必须是内存替身，由进程判定强制
- 出事：`swift test` 把 App 模块装进 `xctest`，而钥匙串条目的 ACL 只列了签过名的 `Sonori.app`；`VoiceOverPathTests`（在有辅助功能授权的 Claude Code 里不再跳过）把 `LineupVoiceDrawer` 挂进真窗口，`onAppear` 走 `VoiceServices()` 默认的 `KeychainVoiceCredentials` 读真实密钥，每跑一次测试就弹一次「xctest wants to use your confidential information stored in "Sonori"」要登录钥匙串密码。隔离判定只看启动参数，测试进程没有这些参数。
- 修复：本 PR `VerificationRuntime.isTestHost`（进程名 `xctest` 或 Xcode 的 `XCTestConfigurationFilePath`）让 `VoiceServices.defaultCredentials()` 与 `TextServiceCredentials.live()` 在测试进程返回内存存储；没显式注入凭据的测试不再碰钥匙串。
- Done right: `CloudPlaybackTests.testTestHostDefaultsToMemoryCredentials` 改前失败（默认是 `KeychainVoiceCredentials`），改后通过；`testEveryIsolatedRunKeepsSummaryKeysInMemory` 同时覆盖 `live()` 在测试进程为内存。凡是 `AppModel`/`PlaybackController`/`VoiceServices` 的默认参数会走系统授权的，默认值本身要认出测试进程，不靠每个测试记得注入。
- Seen 1x (2026-10-20)

### 人设选择必须对应真实播放能力与独立继承
- 出事：2026-10-20 build 19 的系统声音跳过人设，选少女／少妇仍按标准声音试听；改人设还会固定平台音色，页面却承诺随全局变化。首次引导另把项目 ID 与回报的会话 ID 直接比较，无法完成验证。
- 修复：#259 统一人设效果解析，系统声音应用语速音高；只改人设保留音色继承；引导按项目归属匹配回报，并支持首条回报前保存平台声音。
- Done right：先验证试听实际提交的文本、语速、音高及重载后继承；界面说明当前实际效果和项目范围，接收成功与播放成功分开显示。回归红绿与本次构建的 Computer Use 证据见关联 PR。
- Seen 1x (2026-10-20)。

### HANDOFF 的安装行按实际装上的包写，装完再写
- 出事：#254（0996dc9，发版 0.8.0 build 18）在装机前就把 HANDOFF「本机安装」写成「v0.8.0 发行包（Developer ID 签名并公证）」。实际装机时安装入口拒绝把已装的 Apple Development 身份换成 Developer ID（10-19 升的硬规则在起作用），本机装的是同一 main 用 Development 证书重签的包，HANDOFF 和实际不符，只好再开 #255 更正。
- 修复：#255（e0b7989）把安装行改成实际情况：同一 main、Apple Development 证书签名、安装入口不允许换身份。
- Done right: #254 的发版结果评论按实际写了「同一 main 以 Development 证书重签装成 build 18」。HANDOFF 的安装、发版状态行在命令跑完后照结果写，不在 PR 里按预期先写。
- Seen 1x (2026-10-20)

### squash 合并时把 PR 正文里的验收三项带进 commit 正文
- 出事：2026-10-20 #228（10f245d）和 #230（9519f80）的 PR 正文写全了回退测试、真实使用情况和没跑到的项目（包括 `test-zcode-dsh-app.py` 在 main 上已坏、`features.codex_hooks` 未核实这类要后人知道的缺口），但 squash 合并后 commit 正文是空的。只看 `git log` 的人看不到这些缺口，和同日 #233、#260 等带正文的提交不一致。
- 修复：没有补救提交（main 不改写历史）；本条只约束之后的合并。
- Done right: #260（e2ef601）、#268（3165c6c）的 commit 正文带着验收三项。squash 合并时用 PR 正文当 commit 正文（`gh pr merge --squash --body-file` 或网页上保留默认正文），至少保留「没跑到的项目」。
- 再犯：2026-10-21 #287（694b61b）的 PR 正文写了验收三项（回退测试 `testDshDoesNotInheritPnpmSettings`、真实 `~/.dsh/profiles/desktop` 复现），squash 后 commit 正文只剩两行说明，三项全丢；同日 #288（66f8ddb）带着三项。
- Seen 2x (2026-10-20, 2026-10-21)

### 同一平台的声音不能有默认与平台说话者两份所有权
- 出事：#273，用户在设置 › 平台选千问，阵容 › 平台 · Codex 仍被旧的 MiniMax 自选覆盖；两个入口都叫平台声音，来源文案仍无法消除误解。
- 修复：平台声音只存在 PlatformDefaults.voice，阵容编辑也原子写入这里；项目默认跟随，移除自动错开。旧配置优先设置页选择，无设置时接续平台说话者选择，保留项目手动覆盖。
- Done right：双入口双向选择、重载、升级冲突、新项目跟随及恢复跟随保留人设／朗读设置的行为回归；四条初始回归在修改前产生 12 处失败。
- Seen 1x (2026-10-20)。

### 平台详情页要能直接选这个平台说话者的音色、人设与演绎，不能只放在阵容里
- 出事：2026-10-21 用户点进设置 › 平台 › Grok Bot，只看到「跟随全局」开关，音色藏在开关后，人设与演绎只在阵容（⌘L）侧栏，找不到在哪设。
- 修复：平台详情新增「说话者」段，每位说话者显示「人设 · 音色」，点开即是阵容侧栏同一编辑器；平台默认音色直接显示，不再藏在开关后。
- Done right：同一设置有多个入口时，用同一个编辑视图，不另写一份；入口页至少显示当前值。
- Seen 1x (2026-10-21)

### 替用户跑外部命令行时不继承 Sonori 自己的环境变量
- 出事：2026-10-21 #286 的「安装插件」按钮在真机报 `dsh: plugin command failed`。Sonori 是代理从自己的 shell 用 `open` 启动的，继承了 `PNPM_HOME=~/.local/share/pnpm`，pnpm 改用另一个 store，拒绝 DeepSeek Harness 用 `~/Library/pnpm/store` 装好的 profile（ERR_PNPM_UNEXPECTED_STORE）；临时目录里的空 profile 测试测不出来。2026-10-22 复发：两个会话装好日常 App 后都从自己的 shell 用 `open` 启动它，进程里带着 `ANTHROPIC_AUTH_TOKEN`、`CLAUDE_CODE_MESSAGING_TOKEN`、`XAI_API_KEY`、`SONORI_DEVELOPMENT_CREDENTIALS`、`PNPM_HOME`、`DIRENV_*`；改用 `osascript … launch` 也一样，LaunchServices 会把调用方的环境传给新进程。
- 修复：dsh 只拿最小环境（HOME、DSH_HOME、固定 PATH、用户名、TMPDIR、语言、代理、SSH_AUTH_SOCK）；报错优先显示 pnpm 的 `[ERR_…]` 行，不显示 dsh 指向日志的那一行。2026-10-22 起 `app-lifecycle.py install --apply` 装好后自己启动日常 App：只给正常登录启动的那组变量（HOME、USER、LOGNAME、SHELL、系统的用户 TMPDIR、launchd 的 SSH_AUTH_SOCK、固定 PATH）再 `open`，然后用 `ps -E` 按变量名核对，多出变量就报名字、不报值，与登录项启动的 App 一致。不换构建只重启时用 `app-lifecycle.py start`，同一组变量、同样核对，App 还在运行时拒绝。
- Done right：调用外部工具前先在用户真实的 profile（或完整拷贝）上用 App 将用的环境跑一遍；日常 App 交给 install 或 start 启动，代理不要从自己的 shell 直接 `open` 或 `osascript` 启动它。
- Seen 2x (2026-10-21, 2026-10-22)

### 无插件接入先验官方授权和真实落盘，区分读取与持久化
- 出事：本轮最初把“官方会话 API 存在”当成 Desktop 外部可订阅，又把“不保存正文”的性能要求理解成“不读会话文件”，导致方案绕行。
- 修复：先实测 Desktop HTTP 401 与授权边界，再用真实新任务核对 V4 完成事件和正文；文件监听只存内存游标和有界回合内容。
- Done right：先跑增量读取、半帧、去重、重启基线等行为检查，真实 Desktop 到声音播放单独验证；旧插件请求由 App 返回 410，避免双路。证据见 #290 关联 PR。
- Seen 1x (2026-10-21)。

### 删除目录时同步清理文档与绑定入口
- 出事：本轮清理规划文档和旧站点源码后，AGENTS 仍引用已删除目录，站点绑定仍指向不存在的 worktree，安装说明还保留旧界面操作。
- 修复：删除失效站点绑定，核对文档中的链接、行内路径、版本和命令，并按当前源码修正行为说明。
- Done right：清理交付前同时检查 Markdown 链接和行内入口；历史事故记录不作当前操作指南，现行文档不要求恢复退休目录。
- Seen 1x (2026-10-21)。

### 删除旧协议前追到当前适配器的实际消费者
- 出事：清理旧 DSH 插件解码时，发现当前文件监听仍通过 DSHFileReception 复用 HookPayload 和 completion_id；仅凭命名判断退役会切断正常播报。
- 修复：交付前撤回 DSH 解码删除，只拒绝不使用该协议的 Grok Bot／Herdr；保留 HTTP 410，并增加真实文件监听信封格式的解码回归。
- Done right：先追生产调用链，再判断死代码；新回归在移除 DSH 解码支持时失败，恢复后与完整检查一起验证。
- Seen 1x (2026-10-21)。

### 收窄子进程环境时保留被调工具的解释器路径
- 出事：2026-10-21 #287（694b61b）把 dsh 的环境收窄到系统 PATH，用 npm/pnpm 装的 dsh（`#!/usr/bin/env node` 脚本）因找不到 node 安装失败；#287 只在 Harness.app 自带的 sh 版 dsh 上验过，同日返工。
- 修复：#288（66f8ddb）PATH 加 dsh 所在目录、软链目标目录和 Homebrew 目录，查找 dsh 时补 pnpm 全局 bin；回退测试把假 dsh 改成 `#!/usr/bin/env dsh-test-node`，改前失败、改后通过。
- Done right: #288 的正文明写没跑到的项目（nvm/fnm/volta 管理的 node 仍可能失败）。白名单式收窄环境时，回退测试至少覆盖一种靠 shebang 解释器启动的安装方式。
- Seen 1x (2026-10-21)

### GitHub 关闭关键字对每个编号单独写
- 出事：2026-10-22 PR #323 正文写 `Closes #305 #306 #307 #308 #309`，合并后只自动关了 #305，其余四个工单仍开着，靠事后逐个手动关闭补救；#324 同样漏关 #311–#313。
- 修复：本组 PR 正文改为 `Closes #314, closes #315, closes #316, closes #317`；合并后用 `gh issue list --state open` 核对再汇报。
- Done right：GitHub 只把紧跟关键字的那一个编号当作关联，一个关键字配一个编号；合并后核对工单状态，不以正文写了编号为准。
- Seen 1x (2026-10-22)

### 行内 ⋯ 菜单用默认 Menu 样式，不叠 borderless 修饰链
- 出事：2026-10-22 第三组（#314）给行内 ⋯ `Menu` 加 `.menuStyle(.button).buttonStyle(.borderless).menuIndicator(.hidden)`，单元测试全绿，隔离实例里 AX press、真实点击、长按都打不开菜单，验收时才发现，重打包返工一轮。
- 修复：去掉这三项修饰只留 `.fixedSize()`，菜单成系统默认下拉按钮，AX showMenu 与真实点击都能打开（本组 PR 正文有验收描述）。
- Done right：SwiftUI `Menu` 只改外观也要先在隔离实例点开一次；菜单能否打开没有单元测试能拦，必须真机点击。
- Seen 1x (2026-10-22)

## 删除开发产物前先检查运行引用与应用注册

- 起因与后果：2026-10-23 本机盘点发现多个项目已删除的构建／验收 App 仍有 LaunchServices 注册；删除目录不会自动注销。历史引入提交未确定。
- 修复：本次清理入口改为精确目录注销，包含嵌套辅助 App、已失效路径和同路径多条记录；注销失败或目录内有运行中的可执行文件就保留产物。删除后再核对注册。
- Done right：只处理调用方拥有的临时目录，不停止进程、不重建数据库；正式安装与其他工作区不在清理范围。
- Verify (验证点)：运行 cleanup_app_registrations 的回归，检查运行中副本、符号链接、注销失败及嵌套／重复记录；真实隔离 App 验证另记 PR，模拟测试不替代本机证据。
- Seen 1x (2026-10-23)。


## 语言识别日志不能代替模型正文归因

- 出事：2026-10-24 #350 的专名误判回归通过后，日常 App 的日语摘要仍失败；只看 `detected=zh-Hans` 无法判断是中文输出还是误判，#353 在内存管道核对后才确认 DeepSeek Flash 实际返回中文，TTS 尚未执行。修正翻译还暴露日语膨胀超过摘要上限。
- 修复：日语摘要在语言或长度不合规时，只对已生成的纯文本作一次无额外人设的日语修正；保留风险与未验证边界，按原摘要上限复检，异常结构直接拒绝。诊断正文仅经过内存 FIFO，交付前移除探针。
- Done right：先核对请求目标与实际返回，再判断模型、识别器或 TTS；不能把拒播提示播完当成摘要播完。验证看 ReportTextTests 的中文／超长日语修正与二次失败拒绝，以及同一正文的供应商播放终态；人耳听感单列。
- Seen 1x (2026-10-24)。

### 插件入口要按宿主加载方式验证
- 出事：2026-11-04 Cindy worker 以 `require.main === module` 启动；目标宿主实际用 `createRequire` 加载，入口不会运行。直接调用导出函数的测试和隔离 HTTP 验证绕过了这一层。
- 修复：将可导入的投递函数与无条件启动的 stdio 入口分开。
- Done right：用模拟宿主 `require` 的真实子进程发送 JSONL，核对请求 ID 和响应；协议回归与宿主安装证据分别记录。
- Seen 1x (2026-11-04)。

### 删除旧目录前核对软链消费者

- 出事：本次清理旧 Swift 资源时，文本检索遗漏 `scripts/hooks/sonori-hook.sh` 的软链，离线安装器测试因目标缺失失败。
- 修复：将原脚本原样迁到 `scripts/hooks/`，替换软链；完整 `scripts/check` 修后通过。
- Done right：目录删除前同时核对构建输入、文本引用与 Git 记录的软链；仍在使用的资源迁到现行消费者入口。
- Seen 1x (2026-11-10)。

### 常驻监视器须逐段防符号链接穿越，并以管道中断阻塞读取

- 出事：直接对 FSEvents 返回路径或监听根目录做普通文件打开可能在检查与打开之间发生符号链接穿越；此外常驻 Unix socket 监视器若在 `read_line` 同步阻塞，关闭或禁用平台时线程需等待连接超时才能退出（#421）。
- 修复：在 `sonori-macos-sys` 实现逐段 `openat(..., O_NOFOLLOW)` 的 `open_relpath_regular_file_nofollow` 供 `grok_watcher` 与 `dsh_watcher` 只读打开文件，并为 `herdr_watcher` 将阻塞读取改为非阻塞 `UnixStream` 配合 POSIX `WakePipe` + `poll_fds` 可中断等待（`poll.rs` 单元测试验证跨线程唤醒 `< 100ms`）。
- Done right：FSEvents／外部会话目录读取一律经根目录文件描述符逐段 `O_NOFOLLOW` 验证普通文件，拒绝任何符号链接与目录穿越；常驻 socket／流循环一律配合可中断唤醒管道与关停／唤醒回归测试，防止禁用平台或退出时卡死在阻塞读上。
- Seen 1x (2026-11-14)。
