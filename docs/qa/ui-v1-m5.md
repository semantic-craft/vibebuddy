# UI v1 M5 来源验收（issue #6）

日期：2026-10-12。工作目录为独立 clone `.worktrees/m5-sources`，分支 `codex/ui-v1-m5-sources`，基线 main `6f682fe`。

初版 [PR #17](https://github.com/semantic-craft/sonori/pull/17)；代码受验提交 `c038a03dc8c332fd3969997df65ad1d53f40fb3b`，后续仅补文档链接。

**当前边界：M5 初版及 #18 修补 PR #19 已 squash 合并，#18 已关闭；真实四来源和 Antigravity 实时新回报仍未验收，记录于 SON-10 #9。下文保留各轮历史证据，最终 #18 结果优先。**

## 合并复核（2026-10-12）

固定 `2867efe...817b14f` 的规范轴和规格轴独立复核均未发现阻断，#18 九项均满足本轮验收。工作区与远端 head 未发生代码变化，因此沿用下列实际受验版本，不重复构建，也不把静态复核说成新的运行结果。

证据边界：Cursor 读取计数直接覆盖稳定 user 尾部，tool/空文本/残缺尾部另由解析检查支持；慢扫描验证采用门闩与模拟时钟，不是 18 秒墙钟性能测量。历史两栏/菜单筛选为实际原生点击记录，未混入 42 项自动断言。首次搜索焦点失败原因未确定，失败与同代码成功重放均保留。

远端已于 14:20:25 squash 合并 #19 为 `2e80375969324bce44121f7272dd183304152a7e`，#18 于 14:20:26 关闭；本轮观察到完成状态后不重复合并。文档收尾通过独立 PR，不直接推送 main。下一项 M6 #7；真实来源与完整 VoiceOver/人耳听感继续留 #9，以下“待审、不合并”为历史阶段记录。

## issue #18 最终修补（PR #19）

基线 main `2867efed14d4a79e8ceffeb066c91c1073de377e`；复用 `codex/ui-v1-m5-review-fixes` 与 [PR #19](https://github.com/semantic-craft/sonori/pull/19)，范围限 #18，不做 M6、不合并、不修改已合并 #17。2026-10-12 核实 [SON-10 #9](https://github.com/semantic-craft/sonori/issues/9) 为 OPEN，包含四来源真实接入证据要求；这些证据仍未完成，未因转票而记为通过。

| #18 条目 | 实现与适用验证 |
|---|---|
| 1 多选确认 | 冻结身份和 URL；确认期间刷新 mtime 不丢第二项；已消失的所选身份显示明确提示。`testMultiSelectionSurvivesRefreshWhileFirstAttachmentIsReading` 用门闩暂停首次读取并刷新候选，最终两身份均接入；失效身份不触发额外读取且有 notice。 |
| 2 Cursor 待机 | 按指纹与 settling deadline 轻量跳过；`testUnchangedCursorUserTailSkipsBodyUntilRevisionOrSettlingDeadline` 验证 user 尾部多轮只读一次、变化后等待到截止时间才重新读取，首次仍静默。原 30 秒及 user/tool/部分尾部回归保留。 |
| 3 慢扫描 | 扫描独立于轮询任务，同一时间至多一个扫描；保留真正超过 15 秒未轮询时的离线静默判断。`testSlowDiscoveryDoesNotBlockPollingOrSilenceLiveReports` 锁住扫描，模拟 18 秒内每 3 秒轮询，扫描尚未完成时六条实时回报均排队。 |
| 4 Yobiru | 面板专用说明、JSON 限制与注入 home 下 `.tailmsg/inbox` 默认目录；`testYobiruPanelUsesInjectedInboxAndDedicatedInstructions` 在临时目录核对真实 NSOpenPanel 配置，未展示面板或读取真实 inbox。 |
| 5 Grok scope | 穷尽枚举，Grok 不再落到 Cursor；生产身份继续来自固定缓存账号范围。 |
| 6 错误隐私 | AppModel 的失败状态与操作 notice 仅给固定短原因；原错误进入 OSLog 的 private 字段。`testReadFailureDoesNotExposeErrorPathInUI` 注入带路径的 NSError，断言界面状态不含路径或文件名。 |
| 7 跨账号直接断言 | 故意损坏外账号 transcript，仍先返回身份变化的固定文案，未落入解析错误；保留重启账号与稳定身份断言。 |
| 8 keyDown 线程 | 先检查主线程；若异常地由其他线程调用，原样传回事件，不访问 NSApp、不做同步主线程跳转。仅标量进入 actor 闭包。新增后台调用测试；原精确修饰键及实际状态冒烟保留。 |
| 9 历史两栏 | NavigationSplitView 改为列表＋详情，智能体选择移到列表顶部菜单，按稳定身份筛选；切换智能体清空旧详情选择。原生实例 42389 上实点历史、回报与智能体菜单，观察到唯一分隔条两侧为列表和详情；选“测试助手”后仅余其回报，旧详情清空。最终版另外校正子控件 AX 标识并复验。 |

本轮中间冒烟 PID 44168 的 `searchShortcutFocusesText` 失败，记录 `searchWindowBefore=none`、`window=none`，其余 41 项通过；保留[失败 JSON](ui-v1-m5-fixes-smoke-attempt.json)。在同一实例实点其他输入框后按 ⌘F，AX 焦点回到阵容搜索框；历史菜单与列表的独立标识也已核对。不据此单独归因为产品或外部焦点，随后保持代码和断言不变重放。

**#18 最终验证：** `swift build`、`swift test`、`bash scripts/build-app.sh` 均通过；XCTest **112 项（8 跳过，0 失败）**，Swift Testing **46 项通过**。最终同代码重放实例 **46030：42/42 checks 全 true**，JSON 新鲜度、进程路径/隔离参数、完成后存活均核对，随后退出；[最终 JSON](ui-v1-m5-fixes-smoke.json)。日志 `/tmp/sonori-m5-18-{build,tests,package}.log`、`/tmp/sonori-m5-18-smoke-replay.log`，固定副本 `/tmp/sonori-m5-smoke-46030.json`。期间没有放宽或删去搜索/播放行为断言。最终打包实例 44168 的原生操作也确认 `history-agent-filter` 与 `history-report-list` 为独立标识。

UX：慢发现不压住新回报；历史减少一栏，筛选收进具名菜单。DX：源读取与扫描有明确注入边界，门闩与计数验证真实异步路径；仅 fixture。AX：保留可读菜单标签，新增历史筛选/列表标识；不宣称完整 VoiceOver 验收。代价是非主线程异常回调放行快捷键，宁可不拦截也不崩溃；用户可继续使用播放菜单。

## PR #17 审查修复（2026-10-12）

**并发状态修正：** 远端在 14:03:31 合并旧 head `af6e004`（squash `2867efe`），14:04:16 关闭 #6；本会话没有执行合并或关票。修复 `a2f94a9` 推送到原分支后，已原样移植为 `d29d04c`，新分支 `codex/ui-v1-m5-review-fixes` 基于该 main，源码/测试与受验版本完全一致。真实验收仍未完成，后续历史段落中的“不关闭 #6”表示本轮操作边界，不代表远端当前状态。补丁见[待审 PR #19](https://github.com/semantic-craft/sonori/pull/19)，不合并。


审查基线 `6f682fe...af6e004`，按规范与规格两条轴核对。规范轴 3 项、规格轴 1 项，均已修复：

- **P1 停读**：等待前一连接读取时断开后一连接，旧轮询快照仍启动后者 I/O。现在每次指纹检查前核对当前连接及身份。
- **P1 停读**：来源在 fingerprint 期间关闭后，后台任务仍开始正文读取。现在两个 I/O 阶段分开，正文读取前再次检查 generation、来源开关和当前连接。已经开始的单次同步读取不能撤回，但结果作废，不再启动下一阶段。
- **P2 Grok 账号隔离**：另一账号缺少名册时，旧实现将它从账号集合漏掉。现在只按 transcript/roster 文件名识别账号，不读其他账号正文；不完整缓存也计入多账号歧义。Grok 接入串行，固定范围后取消旧扫描，避免并行接入和过期候选。
- **P2 Grok 候选完整性**：旧实现只列已有 transcript 的 bot。现在按选定名册列所有直接 bot；缺少 transcript 时仍可确认，待文件出现后首次静默补收。已存在文件保留实际大小写及 padding，不假定编码文件名形式。

新增两项停读回归在旧实现均失败（分别观察到 2 次、1 次不应发生的 I/O），修复后通过。新增 Grok fixture 覆盖缺名册的另一账号、仅有名册的账号、未落盘 bot、非规范拼写文件名与迟到 transcript 的静默补收。Cursor 本轮未发现明确规格违例；保留 30 秒边界、完整无 LF、残缺尾部及 user/tool 末条测试，不扩张为可靠 stop 事件。

补充审查逐项处理：

- 多选确认冻结用户勾选时的身份与 URL；不再用会受 mtime/名称刷新影响的完整候选值判断是否继续。来源/自动发现关闭时停止并显示原因，接收仍验证原始身份。
- Cursor 增加非持久化的 settling 截止时间。指纹不变且尚未到 30 秒时只查元数据；稳定的 user/tool/残缺尾部等待文件变化，不每 3 秒重读全文。新增计数测试覆盖等待、指纹变化及截止时间；首次静默规则保留。
- 恢复 Yobiru 文件选择的专用文案、注入 home 下的 `.tailmsg/inbox` 默认目录及已认证主机/from_agent 确认说明。
- `SourceRoots.scope(.grok)` 原来错误落入 Cursor 分支，但生产 Grok 身份使用缓存账号 scope，因此未发现实际串号路径；仍修正为穷尽枚举，避免误用。
- Grok 跨账号测试改用故意损坏的外账号 transcript，确认返回 `changedIdentity` 而非解析错误；并保留重启不换号与固定范围断言。
- `MainActor.assumeIsolated` 保留：此回调是 AppKit 本地事件监视器，[Apple 文档](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/EventOverview/MonitoringEvents/MonitoringEvents.html)明确 handler 总在主线程调用。本轮未发现该线程假设错误。

真实四来源与 AG 实时新回报继续待用户验收；PR 不合并、#6 不关闭。以下原生 PID 99623 及 103 项 XCTest 属于审查前实现的证据。

**审查后最终验证：** `swift build`、`swift test`、`bash scripts/build-app.sh` 全部通过；XCTest Core 47 + App 60 = **107 项，8 跳过、0 失败**，Swift Testing **46 项通过**。新隔离实例 **PID 27988，42/42 checks 全 true**，核对 JSON 新鲜度、可执行路径、两项隔离参数与完成后存活，随后退出。新证据见 [审查后 JSON](ui-v1-m5-review-smoke.json)；旧证据不覆盖本次修复。日志为 `/tmp/sonori-m5-review-{build,tests,package,smoke}.log`，固定 JSON `/tmp/sonori-m5-smoke-27988.json`。

## 实现与取舍

- 四类来源的固定目录只用于发现候选；自动发现默认关闭。勾选并按“确认接收所选会话”后才接收，手动文件入口位于来源页“高级”。Yobiru 既有可选手动接入保留。
- Codex 按原生 session ID 去重并将最新文件列在前面；同一已确认身份的文件轮换自动跟进，新 session ID 始终等待再次确认，不能借“跟进最新”把新会话自动授权。
- Antigravity 只发现 UUID 命名的 CLI 数据库，接收沿用既有终态 + idle + 完整 transcript 校验。不扫描或读取凭据。
- Grok 从文件名识别缓存账号；只读取选定账号的名册和直接 bot transcript。单一缓存账号可列候选，首次确认后持久固定 scope；多账号无法可靠识别当前登录时不猜测，要求手动选择。其他账号即使随后成为唯一缓存也不会自动替换固定范围。重置范围前必须断开原账号所有连接。
- Cursor 仅接受 `.cursor/projects/<workspace>/agent-transcripts/<uuid>/<uuid>.jsonl`；workspace 参与稳定身份。最后一条 assistant 且文件静止至少 30 秒才产生回报，完整最后一行无 LF 也可接收；部分 JSON、最后 user/tool、工具专用内容不当作完成。只推定当前最后一条，不推断遗漏的中间轮次；延迟至少 30 秒。未提供原生时间戳时保留稳定的“未知时间”哨兵，界面显示“未提供”。
- 关闭来源停止后续轮询和候选扫描，取消进行中的扫描并丢弃过期结果；已经发起的单次只读 I/O 无法撤回，其结果也不能继续入箱。关闭自动发现只停止发现，已确认连接仍接收；重新启用、重启、读取失败恢复和睡眠后的补收均静默。
- `SourceConnectionState` 统一 pending/waiting/connected/disabled/failed；阵容与菜单栏统一经完整稳定身份 + `isConnected` 判断，不解析文案。设置、阵容标签及历史筛选均使用枚举。
- P1-2：来源配置移到设置 › 来源，删除历史页的接入 sheet 与播放条；清空待播/停止全部移到播放菜单。原有总开关、勿扰及摘要服务入口保留在通用页；未实施 M6 独立摘要面板或两档提示。
- 来源偏好为 inbox v3 的可选字段，旧快照默认不自动发现。回退旧二进制前应先断开连接：旧版不认识本次来源开关。

## 原生快捷键回归

删除历史页播放条后，宿主菜单中已有的 Emoji `⌘Space` 会被 AppKit 的空格匹配提前处理，原先 `⇧⌘Space` 状态检查失败；增加等待并不能解决。记录的菜单修饰键为 Emoji command=1048576、Emoji control+command=1310720、播放 shift+command=1179648。

App 本地事件监视器只对物理 Space + 精确 shift/command 路由到注册的菜单动作；其他快捷键继续走 AppKit，不改系统设置、不按菜单文案判断。单测覆盖较早出现的无 Shift 冲突项、精确项、其他修饰键和禁用菜单；冒烟通过事件队列验证实际状态变化，不能把“已投递事件”单独当作通过。

## 自动验证

本次标准命令全部完成，代码受验版本以本 PR 的实现提交为准；随后只补文档与 PR 链接。

| 检查 | 本次结果 |
|---|---|
| `swift build` | 通过 |
| `swift test` | XCTest Core 46 项（3 跳过）+ App 57 项（5 跳过），合计 103 项，0 失败；Swift Testing 46 项通过 |
| `bash scripts/build-app.sh` | Release、ad-hoc 签名、严格签名校验通过；未安装 App |
| 隔离冒烟 | `open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview`，PID **99623**，42/42 checks 全 true |
| 新鲜度 | JSON 修改时间晚于本次启动；processID 与 `ps` 中本 clone 的打包路径及两项隔离参数一致；结果生成后进程继续存活，验收后退出 |
| 原始 JSON | `/var/folders/xv/10jyfxzd31z2c276gp0597p00000gn/T/sonori-m1-smoke.json`（固定名称可能被覆盖） |
| 固定副本 | `/tmp/sonori-m5-smoke-99623.json`；仓库[完整 JSON](ui-v1-m5-smoke.json) |
| 原生控件操作 | 同一 PID 上实际打开设置 › 来源，核对四开关、自动发现和高级入口；开启自动发现后列出临时 fixture，勾选后确认按钮启用，确认后显示连接与“补收 1 条（不自动播放）”，点击断开后显示无连接 |

日志：`/tmp/sonori-m5-final-build.log`、`/tmp/sonori-m5-final-tests.log`、`/tmp/sonori-m5-final-package.log`、`/tmp/sonori-m5-smoke-verification.log`。

搜索复验保留 `searchShortcutFocusesText`：改为等待目标键窗口及菜单可用，将 ⌘F 投递到实际事件队列，仍必须观察到文本 firstResponder。先前实例记录过 `window: none`；期间宿主有其他窗口操作，不能仅据此归因为产品或外部焦点。最终实例该断言通过，JSON 记录目标为 lineup。暂停也保留 `pauseShortcutChangesState`，必须实际改变状态；队列投递成功本身不是通过。没有宣称完整 VoiceOver、所有外观或真机来源数据通过。

### 本实例全部 checks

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
- [x] `sourceConfirmedBaselineSilent` = true
- [x] `sourceDisconnectStopsReceiving` = true
- [x] `sourceDiscoveryDoesNotReceive` = true
- [x] `sourceDiscoveryOffClearsCandidates` = true
- [x] `sourceFixtureIsolation` = true
- [x] `sourceResumeSilent` = true
- [x] `sourceSettingsPanelTitle` = true
- [x] `sourceSwitchStopsReceiving` = true
- [x] `windowsRegular` = true

新增测试：

- `SourceDiscoveryTests`：固定目录、禁读目录排除、符号链接跳过、最新稳定身份去重、开关、Grok 多账号拒猜与固定范围、偏好持久化。
- `CursorSourceTests`：29.999/30 秒边界、合法无末尾 LF、部分 JSON/user/tool 不完成、精确路径、身份不串、源文件内容与 revision 不变。
- `SourceSettingsTests`：未确认不接收、首次静默、开关停止实际 reader/fingerprint 调用、恢复静默、自动发现关闭不影响已批准连接、断开停读、读取中禁用后丢弃结果、轮换不改声音身份、新 session 仍需确认、Cursor 首次未稳定回报静默而后续回报正常入队、Grok 首次确认固定 scope 且重启不换账号。
- 原有 `SourceMonitorTests` 继续验证实时新增去重、离线/失败/睡眠静默恢复；改为直接核对状态枚举。
- 原生冒烟新增来源面板标题与独立临时 fixture home；在该实例内走候选发现、确认、停读、恢复、断开和关闭自动发现，不读取真实来源。

## issue #6 真实验收缺口

| 来源 / 能力 | 结果 | 具体阻塞 |
|---|---|---|
| Codex 真实数据接入 | 待用户真实验收 | 仓库禁止代理读取真实 `~/.codex`；未取得限定例外，未枚举或读取 |
| Cursor 真实数据接入 | 待用户真实验收 | 仓库禁止代理读取真实 `~/.cursor`；未取得限定例外，未枚举或读取 |
| Antigravity 真实数据接入及实时新回报 | 待用户真实验收 | 本轮仅使用 fixture；没有用户选定并授权的真实隔离输入，不将旧 SON-04 证据挪用为通过 |
| Grok Bot 真实账号缓存接入 | 待用户真实验收 | 本轮仅使用 fixture；没有用户选定并授权的真实账号缓存输入 |

可由产品用户在隔离实例中选择授权数据，或提供保留格式与事件结构的脱敏导出。脱敏 fixture 只能证明对应格式路径，不能代替真正产品来源的实时验收。上述缺口未完成前不自动关闭 #6；本 PR 先供代码与 fixture 审查。
