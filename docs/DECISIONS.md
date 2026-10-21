# 决策台账

项目方向由用户定，具体执行交给 Bot（2026-10-12，t389u：「开发项目这种事 委托给了你 定好方向 就不要问我 记台账」）。

规则：
- 每做一个影响方向、范围、流程或配置的决定，都在这里追加一条。最新的写在最上面，旧条目不改写。
- 「依据」写 PR、issue 或文档链接；如果依据是聊天里的用户原话，注明 Grok Bot「图灵」聊天的消息编号。

| 日期 | 决定 | 理由 | 依据链接 |
|---|---|---|---|
| 2026-10-21 | 设置 › 平台 › DeepSeek Harness 加「安装插件」按钮：Sonori 调用用户本机的 `dsh plugin --profile desktop add link:<目录>`，自己不写 dsh 配置。插件包随 App 打包（`Sources/SonoriApp/Resources/dsh-sonori`，原 `scripts/hooks/deepseek-harness`），先复制到 `~/Library/Application Support/Sonori/dsh-sonori` 再链接，挪动或更新 Sonori.app 不会断链。只装桌面版 profile；DeepSeek Harness 在运行时拒绝执行并提示先 ⌘Q（dsh 自己要求先完全退出）；找不到 dsh（`/usr/local/bin`、Homebrew、`~/.local/bin`、DeepSeek Harness.app 内置路径）或桌面 profile 未初始化时直接报错。「已安装」读桌面 profile 的 `package.json` 依赖。 | 用户要求按钮直接替用户执行、没有 dsh 时报错；GUI App 的 PATH 不含 `/usr/local/bin`，所以按固定位置找。 | 用户在本会话中的请求 |
| 2026-10-20 | 菜单栏图标改为神社铃（鈴）：三颗念珠串成挂绳、圆铃底部一道开口，代码里按 18 pt 矢量绘制（`SuzuGlyph`），取代头像模板图与彩色状态点。五态各用一种造型：安静＝静止；播报＝铃摆动、左侧泛涟漪；勿扰＝铃身填实加月牙；待播＝右上圆点；暂停＝开口换成两道竖线。头像资源与生成脚本中的菜单栏部分一并删除；Dock 图标不变。 | 用户要和风菜单栏图标，在风铃、神社铃、铃＋青海波三套原型里选了神社铃；模板图只有单色，状态改由造型区分，不再靠颜色。 | 本轮会话用户选择；原型未入库 |
| 2026-10-20 | 接入 Antigravity 桌面版（#256）：平台 `antigravity`（App、IDE、agy 共用一套 harness，默认关闭，按平台 × 项目分说话者，项目取 `workspacePaths[0]`）；`HookInstaller` 新增命名组布局，在 `~/.gemini/config/hooks.json` 写 `"sonori": {PreInvocation, Stop}`，只增删这一组；转发脚本多带事件参数（`sonori-hook.sh antigravity Stop`，查询串 `&event=`），Antigravity 的 Stop 回 `{"decision":"stop"}`。**例外于「不读会话文件」**：Antigravity 载荷无正文、无提示词、无事件名，Sonori 收到钩子后校验 `transcriptPath` 必须解析到 `~/.gemini/antigravity*/brain/<conversationId>/.system_generated/logs/transcript.jsonl`（有 `transcript_full.jsonl` 优先，拒绝符号链接），只读一次尾部 1 MiB：`PreInvocation` 取最后一条 `USER_INPUT/USER_EXPLICIT` 做开场（键＝提示词哈希，一轮多次调模型靠去重合并）；`Stop` 取该轮末尾连续 `PLANNER_RESPONSE` 做回报（键＝提示词＋正文哈希，`fullyIdle` 先 false 后 true 合并），`error` 非空不播。`retiredPlatforms` 去掉 `antigravity`。 | 用户要 Antigravity 桌面版播报；官方 hooks 文档只给 `conversationId`／`transcriptPath` 等字段，没有 `UserPromptSubmit`、`last_assistant_message`。读钩子指定的单个文件一次，与删除的文件轮询不同：无目录扫描、无 WAL 监视、无基线。transcript 记录格式未经官方文档化，按 rutter／jev-guard 两个第三方解析器的共同约定实现，格式不符时静默视为「无本轮」。 | [#256](https://github.com/semantic-craft/sonori/issues/256)、[antigravity.google/docs/hooks](https://antigravity.google/docs/hooks/)、用户本会话「按调研方案开 Antigravity 桌面版接入的 issue 并实现」 |
| 2026-10-20 | 平台接入状态只有一个来源（#239）：`PlatformLink.resolve` 给侧栏、接入进度卡、设置 › 平台和接收提示同一个值；没有可装 Hook 文件的平台（DeepSeek Harness）是 `.external`「等待首条回报 · 由 dsh 插件接入」，不再写「未安装 Hook」；`AppModel.notice` 为空时按各平台状态生成提示，不再固定写「安装 Claude Code 或 Codex 的 Hook」。阵容窗口初始焦点在说话者列表。会话级 `retainsSession` 在加载时清掉（#176 后会话不是行，0.7 导入的会话靠它永远留在文件里），说话者的保留。菜单栏状态项的辅助功能值由 AppKit 侧设置（`StatusItemAccessibility`，按 MenuBarExtraAccess 的办法取 `NSStatusBarWindow.statusItem`），因为 SwiftUI 只把标签放到状态项上（#243）。 | 真机报告：重启后顶部提示「安装 … 的 Hook」而侧栏写「Hook 已安装」；侧栏 DSH「未安装 Hook」而设置页「等待首条回报」；菜单栏图标 AXValue 缺失；state.json 里两个 0.7 导入的 Codex 会话靠 retainsSession 永不过期。 | [#239](https://github.com/semantic-craft/sonori/issues/239)、[#243](https://github.com/semantic-craft/sonori/issues/243) |
| 2026-10-20 | 连接测试结果持久化（#237）：state.json 新增 `verifiedConnections`（`voice:<provider>`、`summary` → 上次通过时间）。任何一次成功合成或摘要就是一次测试，记时间并显示「已连接 · 上次测试 M月d日 HH:mm」；保存／删除密钥、改千问区域、请求失败、改摘要配置都清掉对应记录，回到「待测试」。不做启动时自动复测，也不存密钥指纹：密钥在钥匙串外被改动时，下一次请求失败会把状态翻成「出错」。 | 升级到 build 12 后 8 家全显示「已保存 · 待测试」，用户得逐个重新点连接；测试结果以前只在内存。 | [#237](https://github.com/semantic-craft/sonori/issues/237) |
| 2026-10-20 | 说话者设置按字段继承（#238、#244）：音色、朗读方式、提示规则各自跟随或单独设置，改哪项只固定哪项，选与继承值相同的项不产生覆盖，「恢复跟随」清掉全部；音色链是 说话者自己选 → 平台说话者自己选 → 设置 › 平台默认（→ 全局系统声音），项目说话者的自动错开只在「同平台自动错开音色」开着时分配，该开关 nil 时按平台策略（项目制平台默认开）。阵容行、抽屉「当前音色」与「设置」行写明来源（「跟随 Codex · Luna」「自动错开 · Ara」「跟随平台默认 · Eve」「单独设置：朗读方式」）。加载 state.json 时，`overridesDefaults == false` 的说话者清掉旧版被忽略的 reading／milestoneRule。 | 真机上「跟随默认音色」四个字背后是三种来源，用户按设置页改默认却不生效；抽屉里点一个已选中的语言就把整套设置固化，之后平台默认再改都不跟。#176 的每项目不同音色保留为默认策略，但受开关控制且在行里写明。 | [#238](https://github.com/semantic-craft/sonori/issues/238)、[#244](https://github.com/semantic-craft/sonori/issues/244) |
| 2026-10-20 | 暂停只管本次运行：`InboxSnapshot.paused` 默认 false，加载 state.json 时强制清为 false，「停止全部」留下的暂停不跨重启；菜单栏状态新增「已暂停」（橙点、`pause.fill`），面板卡片在暂停且有待播时写明「已暂停，n 条待播；按「继续」播放」并显示清空入口（#236）。 | 装好 build 12 后半小时回报一条没响：旧版 `paused` 默认 true 且持久化，只有阵容角落一行小字提示。暂停是临时动作，重启后用户不记得也看不见；把它持久化等于让 App 悄悄失声。原来 `testRelaunchDropsPendingJobsAndKeepsPauseSetting` 把持久化当成设定，本次改为相反断言。 | [#236](https://github.com/semantic-craft/sonori/issues/236) |
| 2026-10-20 | 里程碑 ③ 界面按已审原型落地（Claude Artifact XPN3RNHmZAaLEFhetvoRXV 四块画板）：菜单栏面板置顶一张「正在播报」卡（说话者、人设 · 音色、文本）加暂停／跳过／静音 15 分钟三键，全局人设胶囊一键切换，最近 3 条带重播键，底部「阵容 ⌘L／设置 ⌘,」；「静音 15 分钟」就是带倒计时的全局勿扰（`AppModel.muteTemporarily`），到点自动解除，手动关勿扰也清倒计时。阵容改为按平台分节、每个项目（或平台）说话者一行，行尾是静音开关（`store.setMuted`，开关在行按钮之外，不解析文案）；标题行显示「N 位 · M 个项目已静音」。抽屉的人设下拉换成胶囊（`PersonaChips`，「跟随全局」在前），新增「播报」段：前缀语输入框（`setPrefix`）与「新会话自我介绍」开关（`setIntroducesSession`，可回到跟随全局）。设置 › 人设改为双列卡片（首字色块、简介、示例句、配套音色、试听、用作全局、编辑文件）、「标准」单独成一枚胶囊，解析失败在卡片下方列出；「新建人设…」复制内置「严肃播报」为 `custom-N.md`（名字「新人设 N」）并在 Finder 里选中。QA 新增 `--open-menu-panel`（`app-lifecycle.py run --open menu-panel`）把菜单栏面板开成一扇窗，因为状态栏项不在辅助功能树里截不到图。 | 原型是用户审过的；SwiftUI 原生控件按 HIG 实现，不照抄 HTML 的色值和圆角。静音复用勿扰而不是新建一种「丢弃」模式：15 分钟后回报要照常补播，用户只想暂时安静。阵容没有照原型把会话列在项目组下：阵容本来就只显示说话者，会话在抽屉里。 | 用户本会话「实现 AgentVibes 里程碑 ③，并按已审原型改界面」 |
| 2026-10-20 | 前缀语、会话自我介绍、项目级静音（AgentVibes 里程碑 ③）：新增设置 › 播报页（`SettingsPanel.announce`），「任务开始时也播报」从平台页挪来，并加「任务完成时」开关（`SourcePreferences.turnFinishAnnouncements`，关掉后 Stop 回 202 不入队）；「等你决定」没有对应 Hook 事件，不做假开关。前缀语：全局 `AnnouncementPreferences.prefixMode`（只念说话者名／平台 + 项目名／自定义），说话者可用自己的 `AgentProfile.prefix` 覆盖；入队时冻结到 `SpeechJob.prefix`，`SpeechPlan.spokenText` 读前缀语，没有就读 `name`。「只念说话者名」对归并会话读的是说话者（项目或平台说话者）的名字，不再是会话名 `Codex · a1b2c3`。自我介绍：全局开关 `introducesSessions`（默认开，说话者可覆盖），同一会话在本进程第一次自动播报（开场或完成）时说「我是〈说话者名〉，用〈人设名〉的声音」代替前缀语；开场被结果取代时介绍移到结果上；重播不介绍；只有归并在说话者下的会话才介绍（介绍说的是说话者的声音）。静音：按说话者身份（项目或平台说话者）存 `announcements.mutedSpeakers`（带起始时间），静音项目的回报照常进内存并标 `skipped`，不入队；菜单栏「静音 15 分钟」是全局勿扰加倒计时。 | 盲听要分辨「哪个 AI、哪个项目」，会话名的随机尾号做不到；AgentVibes 的 prefix phrase 和 session 自我介绍解决的正是这件事。放在入队时冻结而不是播放时算，和音色、人设一致，队列里的任务不会因后改设置而变。静音存在设置里而不是说话者的 `automatic`，因为说话者会随最后一个会话离开阵容，静音要留下。 | 用户本会话「里程碑 ③ 前缀语、会话自我介绍、项目级静音」；原型 https://claude.ai/artifact/XPN3RNHmZAaLEFhetvoRXV |
| 2026-10-20 | 两点播报（AgentVibes 里程碑 ②）：三平台在智能体接到任务时播一句开场、结束时播完成回报。开场是 Sonori 自己的固定短语（默认「收到，开始处理。」，英日韩各一句），不调模型；人设文件新增 `## 开场`（可带语言码）段，每行一句，按回合 ID 轮换，内置五个人设都写了。语言跟说话者的朗读语言，没有朗读语言就跟音色语言，所以日语音色收到的是日语开场（计划层拒绝给日语音色读非日语文本）。Claude Code／Codex 由 Sonori 在各自 hook 文件同时写 `UserPromptSubmit` 与 `Stop` 两条（同一转发脚本，按事件名区分；UserPromptSubmit 的 stdout 会注进智能体上下文，脚本对它保持沉默，对 Stop 仍回 `{}`），旧的只有 Stop 的安装在启动时自动补齐、不再问一次；DeepSeek Harness 插件在 `turn/start` 发同 `completion_id` 的开始事件。开始与结束是两条回报（nativeID `start:` 前缀区分），同一会话的结果到达时还排着队的开场直接跳过，正在播的不动。设置页「本机 Hook 接收」加「任务开始时也播报」开关（默认开，`SourcePreferences.turnStartAnnouncements`），关掉后开始事件回 202 不入队。 | AgentVibes 的两点协议靠 SessionStart 注入指令让模型自己念开场和结束，口吻由模型即兴；Sonori 不改智能体的上下文，开场改为本地短语：零延迟、不花 token、三平台一致，口吻由人设文件给。不走摘要服务生成开场：那会让「收到」晚几秒出来，失去确认的意义。 | 用户本会话「里程碑 ② 两点播报」；参考 `~/.cache/xerj-ref/sonori/AgentVibes` @ f62c8ff（`docs/technical-deep-dive.md` Two-Point TTS Protocol）、Codex `codex-rs/protocol/src/protocol.rs:1693` `HookEventName` |
| 2026-10-20 | 人设改成文件（AgentVibes 里程碑 ①）：`VoiceStyle` 枚举删除，`SonoriCore.Persona` 从 Markdown 解析（frontmatter：name／description／speed／pitch／voices；段落：声线＝给服务商的发音指令、口吻＝摘要改写要求、示例＝试听句，段名后可跟 ja／en 语言码）。内置五个（严肃播报、清甜、微醺、撒娇少女、火辣少妇）放在 `Sources/SonoriCore/Personas/`，首次启动复制到 `~/Library/Application Support/Sonori/personalities/`，用户编辑的文件优先，坏文件在设置页报出来不静默丢。`InboxSnapshot.persona` 是全局人设，说话者的 `voice.style` 存人设 id 作覆盖；待播任务入队时冻结当时的人设。配套音色只用于中文且不用于千问新加坡区（只在北京端点验证过）；没写某语言声线时不给服务商发指令，口吻按中文回退。 | 用户要的是 AgentVibes 那种「改一个文件就换一种人设」并能随时切换；枚举每加一种都要改代码、发版。文件格式照 AgentVibes 的 personalities/*.md（frontmatter 绑音色 + 口吻指令 + 示例），但音色绑的是 Sonori 自己的服务商。 | 用户本会话「按这个方案开 AgentVibes 里程碑，先做 ① 人设文件 + 音色绑定 + 设置页切换」；参考 `~/.cache/xerj-ref/sonori/AgentVibes` @ f62c8ff（`personalities/flirty.md`、`.claude/hooks/personality-manager.sh`） |
| 2026-10-20 | 来源只留 Claude Code、Codex、DeepSeek Harness，全部走本机 Hook：删除文件轮询（`FileSourceMonitor`）、来源发现、`SourceConnection`、Codex／Cursor／Antigravity／Grok Bot／Grok Build 的文件适配、OpenCode 插件、ZCode 的 hook 续查与额度监控，以及运行健康里的轮询 p95。Codex 改走 `~/.codex/hooks.json` 的原生 `Stop` 钩子（载荷与 Claude Code 同形：`session_id`、`turn_id`、`last_assistant_message`、`cwd`），`HookInstaller` 按平台写 `~/.claude/settings.json` 或 `~/.codex/hooks.json`，只增删 Sonori 自己的一条并先备份；`scripts/sonori-hooks.py` 对已下线平台只保留卸载。Hook 回报一律视为实时，不再有「历史／基线」之分；`admit` 不再按启动时间判历史。旧版导入时下线平台的说话者一并删除。 | 用户只用这三个工具，其他平台和文件轮询是维护成本与内存／IO 的主要来源（真机 1235 个连接）。Codex 在固定参考提交里已有 Claude 兼容的 hooks（`HookEventName.Stop`、`hook_runtime.rs`），Sonori 的 hook 解码器与 CLI 验收脚本本来就走这条路；`config.toml` 的 `notify` 是面向「终端通知」的旧机制（argv JSON、`agent-turn-complete`），没有必要再造一套解析，所以没按用户原话用 `notify`，差异已说明。 | 用户本会话「做精简第二条：只留 Claude Code、Codex、DeepSeek Harness，Codex 改用 config.toml 的 notify hook，去掉文件轮询」；参考 `~/.cache/xerj-ref/sonori/codex` @ 89461ea（`codex-rs/protocol/src/protocol.rs:1693`、`codex-rs/core/src/hook_runtime.rs:396`） |
| 2026-10-20 | 去掉历史页和 SQLite 收件箱：回报与待播队列只在内存里（`LiveRetention`：每会话最新 2 条、最多 15 个会话、超 30 天过期，待播与置顶不裁），`InboxStore` 只把说话者、连接与设置写成 `state.json`（v5，原子写、后台队列合并）；删除 `InboxDatabase`／`InboxHistory`／`InboxRetention`／`InboxChangeSet`、历史页、历史按钮（⇧⌘H）、已读状态、冷区裁剪与写盘／存储两项健康指标。0.7 的 `inbox.sqlite`（或更早的 `inbox-v1.json`）由 `LegacyInboxImport` 在首次启动时只导入说话者、连接与设置，原文件改名 `.migrated-<时间>`，历史回报不导入；导入失败则从空状态启动并在状态面板说明，下次启动重试。进程内用 `seenReportIDs` 去重，被裁掉的回报再被读到也不会重播；重启后第一次读取仍是静默基线，不再用「文件没变就采用已存回报」的捷径。隔离实例把内存回报镜像进 `hook-preview-status.json` 供验收脚本读。 | 用户把产品定为「像饭店收款播报一样听进展」，不需要历史；SQLite 收件箱、冷热分区、分页历史、已读状态和对应健康指标都是为翻历史服务的，占了核心代码三分之一以上，也是内存与写盘的主要来源。只导入说话者与设置是因为用户配好的每个项目的音色不能丢。 | 用户本会话「不需要历史记录功能」「先做第一条：去掉历史页和 SQLite 收件箱，改成内存队列直接播」 |
| 2026-10-20 | 移除 Yobiru 来源：平台注册、只读 receipt 适配、确认弹窗、状态面板的 Yobiru／Helios 桥接／Tailnet 条目和 `.tailmsg` 只读配置一并删除；旧收件箱里的 Yobiru 连接、说话者和回报在加载时清掉并落盘，`yobiruEnabled` 字段不再读写。状态面板「只读本机配置」只剩 Magpie。 | 用户的 agent 基础设施已淘汰 Yobiru，设置页继续显示会误导；留着适配器只会让旧连接轮询失败、说话者显示成「其他平台」。 | 用户 2026-10-19「我们的agent基础设施已经淘汰yobiru了 这里不应该保留它」 |
| 2026-10-19 | #177 Claude Code 用 #176 的同一套项目说话者规则。只用 Stop 载荷里的 `cwd`，不改 hook 转发脚本，也不读 `CLAUDE_PROJECT_DIR`。 | 官方文档说明 `cwd` 进入 worktree 后是 worktree 根、`cd` 后是新目录；`.claude/worktrees/<名>` 是 git worktree，归一规则会收回主仓库，首个项目固定后也不随 `cd` 变化。只有第一次回报时已经 `cd` 到别的仓库才会归错项目，实测常见再让转发脚本传 `CLAUDE_PROJECT_DIR`。 | [#177](https://github.com/semantic-craft/sonori/issues/177)；[Claude Code hooks](https://code.claude.com/docs/en/hooks)、[Worktrees](https://code.claude.com/docs/en/worktrees) |
| 2026-10-19 | #176 Codex 按「平台 × 项目」分说话者，不跨平台合并：同一项目在 Codex 和 Claude Code 里是两个说话者。项目键只读文件求得：git worktree 顺 `commondir` 归主仓库；有 `origin` 用归一后的远端 URL（独立 clone 也归同一项目）；否则用仓库根或 `cwd` 的真实路径；没有 `cwd` 归平台说话者。会话的项目在第一次拿到 `cwd` 时固定，之后不变。未改动的项目说话者沿用平台说话者的朗读设置，音色自动选一个本平台其他说话者没用的同供应商音色；最后一个会话被清理后，未改动的项目说话者一并删除。旧档案不迁移。 | 跨平台合并要新造不属于任何来源的说话者并改阵容汇总，改动大；平台 × 项目只在现有平台说话者下加一层。目录名会撞名，所以不用目录名作键。Claude Code 的 `cwd` 会随 `cd` 和进入 worktree 变化，固定首个项目避免同一会话中途换声。 | 用户 2026-10-19「你觉得哪个设计起来更简单就用哪个」；[#176](https://github.com/semantic-craft/sonori/issues/176)、[#177](https://github.com/semantic-craft/sonori/issues/177)；[Claude Code hooks](https://code.claude.com/docs/en/hooks) |
| 2026-10-19 | 恢复 Claude Code 来源（命令行与 Claude 桌面 App 的 Code 页），推翻 2026-10-14 PR #90 的移除决定。只接 `Stop` hook 的 `last_assistant_message`，不读转录文件；`SubagentStop` 不播报。新来源默认关闭；在平台详情点「安装 Hook」才写 `~/.claude/settings.json`（先备份，只增删 Sonori 自己的一条，解析失败不改文件），同时打开接收。一个 Claude 会话一个身份，并入平台说话者。 | 用户现在主要用 Claude Code，需要它来测试 Sonori。官方文档建议播报类 hook 用 `last_assistant_message`，转录文件在 Stop 时不保证写完。Stop 载荷没有轮次 ID，所以用 `prompt_id`（如有）加正文哈希去重：同一次投递重试只存一条，正文完全相同的两轮会被合并（概率低，可接受）。 | 用户 2026-10-19「增加对Claude code desktop的支持，这样我才能测试」；[Claude Code hooks 文档](https://code.claude.com/docs/en/hooks)；本 PR |
| 2026-10-19 | #9 的用户手动验收收窄为三项（两个 bot 试听、一次真实播报、一次重启），只在 HANDOFF「用户验收清单」维护；整机断网、注销后登录项、系统字号／对比度／减弱动态、胶囊切换 Space 改为 0.5.0 已知限制。 | 这些项已有局部证据，剩余风险小；用户时间只花在只有人能判断的听感和真实钥匙串上。同类过度验证在 10-16、10-18、10-19 三次出现。 | 用户本会话原话：“okay skip it”；[#9](https://github.com/semantic-craft/sonori/issues/9) |
| 2026-10-19 | #168 VoiceOver 完整走查不阻塞 0.5.0，写为已知限制，#168 留到发版后。代理在复核 PR、构建与测试通过后可自行 squash 合并 PR（含自己开的），不再等用户点合并。 | PR #170 的阻断窗口 `WindowSharingSessionButton` 是 macOS 在窗口被录屏／共享时附加的控件，来自验收工具录屏；不录屏启动隔离实例时用 CoreGraphics 列窗口，Sonori 只有阵容、设置等正常窗口，没有该窗口。读屏标签与键盘路径已有，剩余是完整人工走查。用户多次手动合并未成功，明确要求代理直接合并。 | 用户本会话原话：“when you think something should be merged, you merge it for me”；[#168](https://github.com/semantic-craft/sonori/issues/168)、[PR #170](https://github.com/semantic-craft/sonori/pull/170) |
| 2026-10-18 | #166 本版不再把“相对固定启动基线运行一小时 footprint 增长 ≤50 MiB”作为硬发布门槛；保留原始基线、67.69–67.89 MiB 超限的历史结论和 App 内 #141 的 50 MiB 运行健康告警。发布判断分别看首次使用后的驻留成本、暖机后的持续增长、峰值及用户可感知故障；不另造替代数字，不用滚动窗口把旧失败改成通过。现有证据允许继续审查独立修复与 #9 体验验收，不自动证明 #162 内存改善或批准发布。 | 50 MiB 来自 #135／#141 的初始健康告警，#9 原始验收清单没有独立内存数值门槛。61.02 分钟实测末点 107.39 MiB、内核峰值 137.33 MiB，固定原始基线增长 67.69–67.89 MiB；第 10–60 分钟 footprint 净 -2.95 MiB，末 10 分钟 +5.14 MiB 含重开取数，约第 15.68 分钟到结束后活堆 +0.30 MiB。首次使用成本真实存在，现有样本不支持把全部增量认作持续业务对象泄漏，也不足以证明无泄漏；框架缓存、分配器驻留和测量扰动仍未完全归因。持续增长、内存压力及长时间真实用户影响若有新证据再针对性处理，不以重复窗口微调或无新候选的一小时复验代替进度。 | 用户本对话确认 #166／#168 实施；[#166](https://github.com/semantic-craft/sonori/issues/166)、[#141](https://github.com/semantic-craft/sonori/issues/141)、[#135](https://github.com/semantic-craft/sonori/issues/135)、原一小时 QA |
| 2026-10-17 | #159–#161 收尾：统计在 SQLite 写入器队列合并已存与待写状态，不因读计数提前 flush；健康行数上限按数据库总行数（与裁剪一致），同时显示冷热数量。凭据读取在独立工作线程执行；写入与旧 ACL 的条件修复共用串行队列。写入不套用读取超时的“返回失败”策略；等待超过 5 秒只提示结果未确认，最终系统结果到达后才更新缓存/配置，同服务商重复写入拒绝；进行中的配置变更不能让摘要或朗读混用新旧密钥。 | 读统计不破坏写入合并；超时的 SecItem 读取可能继续占用线程，不能阻挡后续保存/删除；SecItem 写入开始后不可保证取消，提前报失败并允许重试会有晚到覆盖风险。用户明确只交 PR、不合并、不安装，真实环境留后续。 | [#159](https://github.com/semantic-craft/sonori/issues/159)、[#160](https://github.com/semantic-craft/sonori/issues/160)、[#161](https://github.com/semantic-craft/sonori/issues/161)；QA |
| 2026-10-16 | #139 未改档案自动清理：在既有 `InboxStore.cleanUpSessions` 上收紧规则，不另起第二套清理。短期会话档案仅在同时满足「用户从未改动（音色、昵称、置顶、自动朗读、风格、朗读设置、里程碑规则、分组、头像等任何保存过的选择均算已改动，置顶一次即置 `retainsSession = true`；置顶平台说话者下的会话同样豁免）、30 天内热区与冷区均无回报（冷区在 SQLite 写入器队列上用 `reports_agent` 索引按 identity 查 `max(received_at)`，主线程不等待）、无活跃或温连接（`SourceActivityTier.active`／`.warm`）」三条件时自动删除。`overridesDefaults == nil` 的旧档案改按实际保存的选择判断 `hasOverrides`／`hasSavedChoices`，不再一律视为已改动。删除档案时同事务调用 `InboxRetention.apply` 按既有孤立连接规则清理超过 30 天的无引用连接，`disconnectedSessions`、来源开关与每个 Bot 的选择保持不变；`FileSourceMonitor` 记录曾完成基线的路径，被删档案的会话文件后续再产生新回报时过滤已超 30 天的旧记录，按新档案接回并正常入队播报。`InboxColdTrim` 增加 `removedProfiles`（向后兼容缺省 0），同一分钟清理与 `pruneCold` 合并计数，状态面板「历史裁剪」行显示「已裁剪 N 条，清理 M 个档案，最早保留到 某日」 | 此前 `hasOverrides` 用 `overridesDefaults != false` 使旧档案永不清理，且 `cleanUpSessions` 只看热区 2000 条快照、不看冷区也不看活跃／温连接，会误删仍有冷区近期回报或刚连上的会话；孤立连接若等热区回报变化才清理，被删会话再出新回报时无法走新会话接回播报 | issue [#139](https://github.com/semantic-craft/sonori/issues/139)、[#135](https://github.com/semantic-craft/sonori/issues/135)、[PR #152](https://github.com/semantic-craft/sonori/pull/152) |
| 2026-10-16 | #137 收件箱改用系统 SQLite（复用现有 `CSQLite` 桥接，不加依赖），不用 GRDB、也不把 JSON 拆成更多文件。库在应用支持目录 `inbox.sqlite`，WAL + `synchronous=NORMAL`，页大小 1024；回报（不含正文）、正文、档案、连接、待播、设置、别名分表，`meta` 记 schema 版本与迁移来源。写入器在写入器队列上对已提交代与暂存代做差，每批一个事务，只写变化的行；索引列只在值变化时更新；与回报正文相同的待播文本不重复存。行序用不建索引的 REAL `position`，新行插在已存邻居之间，只有已存行被重排才整体重编号。写盘计量用 WAL 钩子（帧数 ×（页 + 24 字节帧头）），检查点拷回主库不重复计；钩子取代自动检查点，满 1000 帧时被动检查点。首次打开迁移 v4（或更早）JSON：一个事务内写入并读回逐字段比对后提交，再把清单和正文改名 `.migrated-<UTC 时间>` 备份。SQLite 接手失败时继续用 JSON，`storageNotice` 进状态面板「收件箱存储」，下次启动重试；JSON 本身读不了（损坏或缺正文版本）时不能"继续用 JSON 运行"而不丢数据，维持原 JSON 路径的启动失败、不改名、不留空库。`InboxStore(url:)` 仍是纯 JSON（现有测试与回退用），App 用新的 `InboxStore(url:database:)`。 | GRDB 是新依赖且只用到一小部分；拆分 JSON 仍是整文件重写，写盘随条数增长。4096 字节页时一条新回报固定要动约 7 页（表叶、id 与两条索引叶、正文叶、待播叶、文件头），已超 16 KB，1024 页把固定成本压到约 7 KB。Linux 实测：状态变化 1–3 KB、51 KB 正文的新回报约 60 KB，100 条与 2000 条完全相同 | [#137](https://github.com/semantic-craft/sonori/issues/137) |
| 2026-10-16 | #141 运行健康自检：阈值判断是 SonoriCore 纯映射 `HealthAssessment.evaluate(current:baseline:)`（内存 > 300 MB、1 小时增长 > 50 MB、写盘 > 50 MB／时、轮询 p95 > 100 ms、卡顿 > 5 次／时、存储达安全上限 90%；MB 按 1,048,576 字节；90% 边界用整数向上取整）。写盘字节与卡顿次数存累计值，取「至少早 1 小时的最近样本，否则最早样本」作基线求差，不足 1 小时按实际分钟数标注、不外推。安全上限沿用 #135 的 512 MB／200,000 条，SQLite 之前按 v4 manifest 加正文文件大小和内存回报数计算。轮询 p95 取最近 120 轮整轮墙钟耗时（含主线程外读取）。心跳每秒一次，前一个未执行时不再投递，一次长卡顿只记一次。超限只在面板与导出显示；采样器不持有播放器或队列引用。MetricKit 只记卡顿／CPU／磁盘写入诊断条数到 OSLog，复用 `SourceLogLimiter`；隔离实例不订阅 | 满足 #141「一眼看出是否健康」且不出声；纯映射让每项阈值可在「刚好不超／刚好超出」两侧测试；累计值求差使计数器不需要按小时清零；以整轮墙钟计 p95 才反映用户感知的轮询延迟；心跳去重避免一次 3 秒卡顿被记成 3 次 | issue [#141](https://github.com/semantic-craft/sonori/issues/141)、[#135](https://github.com/semantic-craft/sonori/issues/135)、本 PR |
| 2026-10-16 | #136 图灵审查第 1 项修正：协作模式（`persistDelay > 0`）合并窗口到点时在写入器串行队列上异步提交（`InboxWriting.commitInBackground`），主线程不等待，失败结果回主线程写 `persistFailure`（以提交序号丢弃过期结果）；只有退出、系统睡眠、同步模式（`persistDelay == 0`）、启动迁移以及既有的 hook 回执确认走等待式 `commitNow()`。等待式路径改为 `DispatchWorkItem` 提交后 `wait()`，不再用裸信号量等 `.utility` 队列；`InboxPersistence` 的写入计数改为锁保护。v4 格式与对外 API 不变 | 首版只把编码换了线程，定时 flush 仍让 MainActor 等完整个提交，未达到 #136「主线程只更新内存快照」的目标；裸信号量不传递等待方 QoS，会造成优先级反转；有了异步提交，计数会被写入器改、被主线程读，需要同步。`DispatchQueue.sync` 内联执行是 GCD 文档行为 | [PR #147 图灵审查](https://github.com/semantic-craft/sonori/pull/147#issuecomment-6207977466)、issue [#136](https://github.com/semantic-craft/sonori/issues/136) |
| 2026-10-16 | #136 收件箱持久化预备：每次 `update` 产出 `InboxChangeSet`（按报告／正文／档案／队列／连接／设置归因；`isEmpty` 以整快照相等为准，归因遗漏只会多写不会丢改）；编码、哈希与写盘移入串行 `BackgroundInboxWriter`，`submit` 只暂存、`commitNow` 才提交，提交失败保留暂存并由 `flush()` 用最新内存重试；`flush()` 同时接管退出与 `willSleepNotification`；`InboxStore` 暴露 `commitCount`／`writtenBytes`。v4 文件格式与对外 API 不变 | 满足 #136 验收，让 #137 SQLite 只需「换写入器」。同步路径不再把整份编码放在主线程；`DispatchQueue.sync` 按 GCD 文档会尽可能在调用线程内联执行，故提交改为异步派发到写入器队列（等待方式见上一行修正） | issue [#136](https://github.com/semantic-craft/sonori/issues/136)、本 PR |
| 2026-10-14 | 补记 [PR #93](https://github.com/semantic-craft/sonori/pull/93)：AGENTS.md 增加验收记录硬规则（commit/PR 须写回退测试、真实使用、未覆盖项；动手前读 LESSONS.md；同一教训 3 个不同日子出现升硬规则）；LESSONS.md 新条目改用 magpie 四行格式。#93 合并时未同步 HANDOFF/DECISIONS，本 PR 补齐 | 纯文档 PR 仍须遵守「每个 PR 同步更新进度与台账」；漏记会导致后续会话看不到流程硬规则的生效时间 | [PR #93](https://github.com/semantic-craft/sonori/pull/93)；本 PR |
| 2026-10-14 | PR #90 移除 Claude 安装目标、载荷适配、转录尾读、平台入口与正向测试；不迁移或删除旧用户数据，不执行本机卸载 | 用户明确已不使用 Claude；保留其余已支持平台。缺少来源参数或退役来源明确拒绝，不再猜成其他来源。真实 CLI 事件、去重、摘要触发和模型成功分别计证 | 图灵 08:15:24「claude 我们现在不用了，可以把claude 删掉」、08:15:30「连 Mac 上的 Claude 一起卸载」；入口划定本轮只改 Sonori，tracked request `e5a99881a4b3b21f`；QA |
| 2026-10-14 | 保留完成回报接收、hook 与摘要，删除额外 App 不代表删除能力；Sonori 以 loopback 接收复用既有管线，不迁入 VibeBuddy 会话仪表盘。兼容仅限本机传输 token/载荷；新平台只接受鉴权主动推送，不自动扫描。Cursor 用转录稳定记录去重，无可靠锚点则拒绝 | 用户需要的是原有回报能力与更轻的应用；旧 OpenCode idle 无正文，必须用新插件取最终消息，不能把生命周期当完成。所有正式配置/安装留待之后，本次只 PR | tracked request efe103d29e705b7e；QA |
| 2026-10-14 | 以 VibeBuddy 白猫轮廓为参照生成猫耳耳机小女孩；石板蓝底、无绿色，菜单栏使用同造型黑色 alpha template，保留状态点逻辑；先交图与 PR，不合并安装 | 用户明确头像方向且继续 Sonori 名称；原生状态栏两种系统外观同为白色前景，按实际视图证据报告，不伪造浅底截图 | tracked request 782ee38b23822e9f；QA |
| 2026-10-14 | 设置四页保留共用 NavigationSplitView，宿主启用 fullSizeContentView/透明统一标题栏并去掉自动横线；不改内容或业务 | 仅去线仍留下底板台阶；完整原生宿主配置让侧边分界连续到顶，避免自定义坐标与补偿 padding | tracked request 42ee3fbab99bd298；QA |
| 2026-10-14 | 状态按 actual/expected/fixHint/evidence 分层；未知不推断健康。配置只读白名单，JSON 变化才写，提示防抖限频。保活默认关闭，只持有自己的系统断言，结束 120 秒释放 | Amphetamine 5.3.2 start/end 无归属保证，不能安全接管；采用无 Apple Events 的独立断言。外部任务需明确手动确认，不推断真实会话活动 | tracked request 5f1824bc748d5462；QA |
| 2026-10-14 | 保留轮询，将已基线连接指纹合并为一个后台任务；每批回报一次原子事务，冲突整批回滚；补缓存硬上限、失效路径清理及日志限流 | 合成 CPU 改善有实测，唤醒无明确改善，不切换 FSEvents；不加账本、不改来源格式及保存的选择 | tracked request 2cdcd261694b55ad；QA |
| 2026-10-14 | 汇报编辑只以 finalText 为事实；表达偏好独立 JSON 字段；日语生成及 TTS 前两道语言检查。风格写独立小文件；共享内存缓存 900/15 秒、64 条、3 个在途。仅新来源选择 Gemini Aoede / Grok Eve，未配置不宣称连接可用，已有选择不迁移 | 保持来源与 grab 接入契约，避免中文回退进入日语音色；不移植自动摘要定时器或 notice ledger，不读真实 inbox 或凭据，不合并/安装 | tracked request 99445bb05308388b；QA |
| 2026-10-14 | PR #82 追加：菜单状态点固定橙/蓝/紫；首次引导宽度进入 Theme；阵容窗口内精确处理 ⌘F，工具栏使用 NSSearchField，声音侧栏保留原有焦点行为 | 排除系统 accent 变绿；修复程序切窗后命令未执行及工具栏文本焦点失败，保留原冒烟断言并防止事件消费被误记为跳过。真实收件箱副本和 5 分钟性能比较待用户明确授权 | 追加 QA |
| 2026-10-14 | SONORI-LITE-1 按既有说话者置顶豁免回报保留；非置顶最近 30 天/2000 条，零日期清理。正文内容寻址、v4 manifest 原子提交，保留 2 秒合并；JSONL 首次尾读 128 KiB，后续读全增量（64 MiB 上限），字节位置 ID 做旧记录别名迁移。菜单栏猫头 17pt、状态点 6pt，待办数映射为未读数 | 用现有领域概念完成瘦身，不加待办/单条置顶产品；保护迁移与崩溃一致性，避免只看最新尾部遗漏繁忙来源完成事件。迁移本身保留信息，随后按授权政策裁剪；旧 App 不兼容 v4。只交 PR，不合并/安装 | SONORI-LITE-1 委派请求（用户经 Grok Bot 于 2026-10-14 02:04:56 选择另开工作会话，tracked request cc885a7b53e78190）；QA 与取舍 |
| 2026-10-13 | 用户要求“再来一次”后只重播已有 Ara/Aoede，不更改绑定或恢复积压队列；用户听到一段中文、一段日文，纠正双日语标记，只确认有声，不当作接受或双日语通过 | 试听执行与用户接受分别计证；解锁只解除 GUI 阻塞，不补造剩余验收 | 用户本轮回复、重播证据 |
| 2026-10-13 | PR #64 续接按用户“配进 App”明确授权，将 op 取得的 OpenAI/MiMo/普通 Grok 与 Gemini 摘要 key 通过 App 安全字段保存到 Sonori 专属钥匙串；仅固定合成音频/文本做真实 API 自检，保留原默认朗读和声音分配。当前 dist 重签为与安装包相同的 Apple Development 身份，仅修改生成产物，不替换安装包。MiMo ASR 402 不充值，日语摘要范围偏差只记质量风险；Mac 锁屏后停止 GUI 操作并要求用户手动解锁 | 普通 App 持久配置与开发环境内存加载分开；不输出凭据、不进代码/日志/Git、不改 ACL，不把签名/认证同时改变后的成功认定为单一根因。来源和其它 UI 功能仍只验收；完整 SON-10 与用户听感未确认，不关闭 #9、不合并 PR | 用户本轮 Touch ID 已完成并要求续接、服务商结果、当前验收 |
| 2026-10-13 | 按本轮用户明确授权通过 op 读取服务商 API key 并做固定样句真实自检；新增最小 MiMo TTS 适配器及中英目录，补 OpenAI/MiMo 开发白名单。保留日语声音分配，不新增 ASR/麦克风产品界面；来源、字号与钥匙串阻塞只记验收，不顺手修复。1Password Touch ID 阻塞下保留部分结果，PR 不关闭 #9、不自行合并 | 凭据只在内存传递；API 成功、App 保存、GUI 播放、人耳及完整流程分别计证。MiMo 没有日语预设，不能充当日语分配；千问 CLI key 被拒不推断所有 key 不可用。未完成 App 配置及 ASR/摘要自检不能写成全配齐 | 用户本轮 SON-10 与全服务商任务、本机验收、服务商结果 |
| 2026-10-13 | 为 Helios 提供本机专用 App 包，内置启动器加载项目白名单后 exec 原生 Sonori；直接 Finder/Dock 打开即可使用 Grok，旧外部 .command 入口退役 | 复用 1Password Environment 规范且 key 仅在内存，不回写 Keychain、不设置全局环境；普通发行包不依赖开发工具，本机包禁止分发 | 启动 QA、用户“直接打开 Sonori 就能用 Grok，不用专门的启动脚本” |
| 2026-10-13 | S11 将 CodexSessionName 提升为共享 SessionTitle，三个会话平台统一清理显示名：用户包裹标签取内容，已知系统前导整体跳过，去掉开头的斜杠命令；空值用已有项目／工作区名加「会话」，无元数据则「项目 · 会话」。未知标签及正文中的命令保留 | 只处理展示推导，保留自定义名优先级、Cursor 工作区前缀及重名区分；不改身份、需求原文、接收、播放或存储格式。当前计划只到 S10，按本轮用户授权补 S11 行；#9 保持开放，不合并 PR | 用户本轮 S11 范围、S11 QA、UI-PLAN |
| 2026-10-13 | S10 只修显示名和相对时间：Codex 从已读取的 rollout 提取首条真实用户消息（已有来源标题优先），跳过 AGENTS／环境等前导；缺失时用 cwd 项目名加「会话」，无项目元数据则显示「项目 · 会话」。旧档案通过内存展示名更新，不改存储格式与需求上下文；不新增 thread/list 或 app-server 访问。相对时间负差值钳为零，0–5 秒显示「刚刚」，历史列表复用菜单栏与阵容组件，详情保留绝对时刻 | 现有适配器只读 rollout；独立提取展示元数据可修复指令被当标题的问题，同时保留来源身份、接收和播放判定。沿用 Theme、AXID 与原生布局；#9 保持开放，不合并本 PR | 用户本轮 S10 明确范围、S10 QA、UI-PLAN |
| 2026-10-13 | S9 仅打磨展示：侧栏最小/理想宽度采用 260/280pt token 并允许文字换行；相对时间统一 zh-Hans；试听期间只显示一个停止按钮，闲置时不显示残留试听状态 | 宽度是为正文与 28pt 操作区作的布局推断；只读暴露既有 previewing，不改接收、播放流程或存储。星标沿用现有 IconButton，历史保留绝对时刻；不扩展后续切片 | 用户本轮六项要求、S9 QA、[DESIGN-SPEC](DESIGN-SPEC.md) |
| 2026-10-13 | S8 统一界面为平台／说话者／我的分组／提示音／朗读；重名账号用确定排序的展示序号，原始身份只留 tooltip 和高级区，缺少名称仍按 UI-PLAN 回退短编号；补齐状态值、选中勾号和高对比描边，减少动态效果覆盖原生展开；删除 Pearl 和已无生产调用的音色筛选辅助代码 | 仅修改展示及焦点行为，不改接收、播放逻辑或存储。账号展示序号不作为身份键；名册变化时可重新编号。S1–S8 实现完成，真机 VoiceOver、深色模式、真实多平台、自动接收、字号和点击区域仍留 #9；S8 开 PR 后停止，不合并 | S8 验证、UI-PLAN S8、用户本轮明确范围 |
| 2026-10-13 | S7 对 Codex／Cursor／Antigravity 默认自动接收，平台详情可关闭；新会话跟随平台默认并标「新」，首次查看后消除。推翻 M5 的会话逐个确认规则；Grok／Yobiru 首次确认与平台停用不变 | 无新接收回报满 7 天归入已结束，满 30 天只移除 profile；按持久报告 receivedAt 计时，无回报从接入时间计时，旧无时间档案从首次清理计时。用户覆盖过（含改名／分组／静音）或当前钉住者豁免，旧显式声音档案保守保留。保留连接检测新回报，重复历史不会复活；历史保存名称和平台，可按当前平台默认重播。显式断开的身份不自动重连。仅新增可选字段，版本仍为 3，不改来源文件 | [PR #45](https://github.com/semantic-craft/sonori/pull/45)、UI-PLAN S7、S7 验证、用户本轮明确授权 |
| 2026-10-13 | S6 在 PR #39 以 merge 合入 S5.5，统一使用 Theme、SonoriRow、IconButton、SectionHeader、EmptyState 和 AXID；行／输入框圆角 6，头像 24，动作区 28，时间戳用 meta，其余文字 body。移除两份阵容视图的设计检查排除 | DESIGN-SPEC 为最终规范，取代此前 S6 局部外观；共享行动行只组合原生按钮与焦点状态，动作在悬停或键盘聚焦时显示，动效遵循 Reduce Motion；不改接收、播放和存储格式，不提前实现 S7 | [PR #39](https://github.com/semantic-craft/sonori/pull/39)、[DESIGN-SPEC](DESIGN-SPEC.md)、本轮验证 |
| 2026-10-12 | PR #39 复核修正按最新尺寸硬规则执行：S6 正文与说明统一 body，仅时间戳 subheadline；常规控件、28×28 图标点击区、32pt 最小行高、4pt 行间距、8pt 行圆角与细边框，悬停加深，0.15s 动效随减弱动态效果关闭 | DESIGN-TOKENS 中 caption 的旧例子与本轮明确指令冲突，取硬规则；只调整 S6 表面及其共用平台徽标，不提前回扫其他切片。通过 merge origin/main 保留 #37/#38 的条目，PR 继续待复核，不合并 | [PR #39](https://github.com/semantic-craft/sonori/pull/39)、尺寸硬规则、[设计 token](DESIGN-TOKENS.md)、用户本轮复核要求 |
| 2026-10-12 | S6 将阵容改为平台侧栏、列表与分组检查器；仅显式创建的旧 `lineupDepartments` 映射为「我的分组」，来源名册部门不自动显示；移动分组不改声音，预设包须显式套用 | 不改收件箱格式或接收／播放管线。按已有 Cursor 工作区与完整账号范围折叠，Codex/Antigravity 缺项目元数据时保留独立行。「已结束」仅交付筛选入口与明确空态，归档分类／7 天隐藏／30 天移除属于 S7。钉住以完整身份存入进程隔离兼容的 ShellPreferences，当前用于优先排序，S7 需复用此状态保护清理。固定拖拽身份 JSON 键序，避免折叠和钉住键不稳定 | UI-PLAN S6、S6 QA、用户本轮范围 |
| 2026-10-13 | S5.5 统一 Theme、四个共享组件与 AXID；macOS meta 使用 subheadline 11pt；正文与状态说明使用 body，图标点击区至少 28pt，菜单行至少 32pt。设计检查暂时排除 S6 的两个文件，Pearl 仅保留它们仍引用的实现 | 保持 S6 并行边界；复用原生布局和交互，不改接收、播放及持久化。窗口几何集中为现有布局 token，未新增主题系统或 CI | 本轮验证与截图、用户 S5.5 任务 |
| 2026-10-12 | [DESIGN-SPEC](DESIGN-SPEC.md) 取代 DESIGN-TOKENS 成为最终规范（依据 Cursor 与 Grok Bot 实测）：行和输入框圆角 6、卡片 8；悬停填充 8%、按下 14%；动效 0.10/0.15/0.30s；所有 token 集中在 `Sources/SonoriApp/Design/Theme.swift`（含 `.hitArea()` 和行、按钮、空状态等共享组件），标识符集中在 `AXID.swift`；用 `scripts/check-design.sh` 的 rg 检查拦截魔法数字。S6 之前插入小切片 **S5.5**：新建 Theme/AXID，并把 S1–S5 视图迁移到 token（取代原定由 S8 做的回扫）。S6 重写的 LineupWall/LineupVoiceDrawer 由 S6 自己迁移。`Theme.Font.meta` 用 `.subheadline`（11pt），因为 macOS 的 `.caption` 实际是 10pt，违反尺寸硬规则 | 用户定稿 | [DESIGN-SPEC](DESIGN-SPEC.md)、用户 2026-10-12 23:53 |
| 2026-10-12 | PR #34 保留 S5 设置布局，双轴审阅及当前版本真实播放通过后依用户追加授权 squash 合并并更新本机；使用显式 1Password 启动入口，旧包备份 | 保持开发凭据不回写钥匙串，受验二进制与安装产物一致；普通双击行为不变，人耳听感仍独立 | 审阅复验、本轮用户“没问题就合并并更新本机 Sonori” |
| 2026-10-12 | 定稿 [DESIGN-TOKENS](DESIGN-TOKENS.md)：系统 SF 字体，正文 13pt，说明类小字只用于时间戳且仍 ≥11pt；间距 4/8/12/16/20，圆角 4/8/12；只用常规控件，可点区域 ≥28pt，列表行高 ≥32pt；卡片细边框、悬停加深；层级用 secondary/tertiary，颜色用系统强调色；动效 0.15s easeInOut，减弱动态效果时关闭；图标按钮必须有无障碍标签。适用于 S6–S8，并由 S8 回扫 S1–S5 | 用户定稿的 Cursor 风格设计语言，与尺寸硬规则一致（规则冲突时取较大值） | [DESIGN-TOKENS](DESIGN-TOKENS.md)、用户 2026-10-12 23:45 |
| 2026-10-12 | 尺寸硬规则：正文 ≥13pt（.body），次要文字 ≥11pt 并少用，禁止 9–10pt（.footnote/.caption/.caption2 都禁用），控件只用常规尺寸，图标或工具栏按钮可点区域 ≥28×28pt，弹窗行高 ≥28pt；写入 S6–S8 提示词，S8 清查 S1–S5；复核时违反即拒 | 用户认为部分按钮和文字过小，要求不小于 Cursor 和 Grok Bot 的 macOS 应用 | UI-PLAN 尺寸硬规则、用户 2026-10-12 23:44 要求 |
| 2026-10-12 | S5 将设置收为通用／来源／声音与摘要；普通偏好即时写入，摘要模型和地址结束编辑即应用，凭据通过连接 sheet 配置并自动测试，摘要首次启用目标地址前一次确认。平台默认直接编辑 S4 字段，菜单右键直达该平台 | 五个平台统一提供开关；仅补可选 `yobiruEnabled`（缺失沿用启用），复用既有停读和恢复基线，快照版本不变。保留全局候选发现与逐个确认，不显示 S7 自动接收／清理占位；隔离连接 sheet 不发网络请求，也不把跳过当作真实连接成功 | UI-PLAN S5、S5 QA、用户本轮任务 |
| 2026-10-12 | S4 在入队与试听前统一解析说话者覆盖 → 平台默认 → 系统声音／全局朗读偏好；仅加可选字段，快照版本仍为 3，旧档案缺覆盖标记时保留原绑定。新接入默认跟随，自动错开只按已开启的平台分配，分组不参与新分配 | 旧数据无法判断哪些绑定曾被手改，保留原设置避免静默换声；单独设置冻结当前有效声音、规则和朗读方式，恢复跟随清除自动分配。三档规则与摘要选择独立，旧 alwaysRead 保留全文语义；已入队任务不改。平台设置编辑页留 S5，列表布局留 S6，自动接收／清理留 S7 | UI-PLAN S4、S4 QA、用户本轮范围 |
| 2026-10-12 | S3 保留窗口式菜单栏，用原生 SwiftUI 按钮注册快捷键；历史改为菜单栏与阵容工具栏共用的弹出层，先限最近 50 条再筛平台；平台默认／说话者调整暂开来源设置／阵容 | 仅展示和既有动作接线，不提前实现 S4/S5；待播数排除当前项，清空复用既有接口；手动勿扰无截止时间，不伪造到期时刻。快捷键图例由系统应用菜单显示，弹窗不手写符号 | UI-PLAN S3、S3 QA、用户本轮范围 |
| 2026-10-12 | 按用户本轮明确授权创建 Voice key 并保存 1Password；Grok 补齐 28 音色，开发凭据只经项目环境注入且不回写或回退钥匙串；ASR 验证服务可用，不扩展麦克风功能 | 复用现有凭据规范，真实 API 与 Sonori 播放分别留证；保留最新主线界面及人耳听感验收边界，不安装、不自行合并 | 真实验收、本轮用户创建及真实发声授权 |
| 2026-10-12 | S2 仅在 App 层注册现有五个平台；名称先用已有显示名，识别旧自动占位名后用既存需求上下文前 24 字作会话标题，Cursor 带工作区，缺信息回退短 ID；重名附账号／工作区，同范围重名再附平台与可区分的短 ID | 不新增来源读取、字段或迁移；Codex/Antigravity 当前没有持久化项目名，不从路径或正文猜测。完整身份留 tooltip 和资料高级区，卡片与检查器共享名称；后续布局及声音继承仍按各切片推进 | UI-PLAN S2、S2 QA、用户本轮范围 |
| 2026-10-12 | S1 用原生 `.inspector` 分配声音侧栏宽度；设置用 `NavigationSplitView`，详情按页面身份重建并禁用动画，移除详情额外背景。保留现有卡片、四页设置与保存语义 | 仅修布局与切页渲染；不提前实施 S2–S8，不改管线或存储。Pearl 通用样式没有转场，无需全局重写 | UI-PLAN S1、本轮隔离复验、用户本轮任务 |
| 2026-10-12 | 采用 UI-PLAN v2：平台→说话者两层、平台默认声音+说话者覆盖、列表+检查器（不做卡片墙）、历史改弹出层、部门降为可选「我的分组」；按 S1–S8 各一 PR 推进，复核通过即 squash 合并。**S7 推翻 M5「自动发现默认关闭、新会话另行确认」**：Codex/Cursor/Antigravity 新会话默认自动接收，按平台可关；Grok 与 Yobiru 的首次账号确认保持不变；未覆盖的会话 7 天无回报隐藏、30 天移出阵容，历史保留 | 短期会话需逐个确认且永不清理，阵容无限堆积；平台默认声音让新会话无需配置即可播报。保留按平台停用作为控制 | UI-PLAN、用户 2026-10-12 22:01 批准 v2 并指定 S7 默认开启 |
| 2026-10-12 | 按用户 21:29 选定的 Pearl 实现全部原生界面外观；阵容保留原有分段导航，设置改用原生侧栏，保留全部已有动作，不移植 HTML 演示功能；本轮仅开 PR，Refs #9，不合并 | 使用系统语义表面、系统蓝和分组控件；卡片弱化部门底板，空态与浮层统一层级。不新增外观测试，不改变收件、声音、凭据或来源模型 | [PR #28](https://github.com/semantic-craft/sonori/pull/28)、原型依据、Pearl QA、本轮用户任务 |
| 2026-10-12 | 基于已合并 PR #27 交付 Pearl、Graphite、Studio 三版静态审美候选；推荐 Pearl，用户选定前不进入产品界面，不恢复旧 C 的常驻 HUD | 沿用 A 菜单栏 + B 阵容墙；用不同结构比较信息密度与部门组织。仅原型/文档；隔离启动补齐 ui-smoke-test；原生菜单栏与胶囊视觉观察缺口保留，不能以冒烟替代 | 原型与实看记录、[PR #27](https://github.com/semantic-craft/sonori/pull/27)、本轮用户明确请求 |
| 2026-10-12 | 按完整审阅修复 P1 六项；摘要编辑保留凭据 ID、换商覆盖 Key 并撤销旧队列文本服务，关闭删除已知条目；播放写盘失败保留结果供 pump 重试；Edge 在统一发送入口首次确认；胶囊单 Space、标题和关闭按钮 | 修复真实故障与发送披露，不增加新框架；三态冒烟跳过只代表环境不满足，不能算通过；删除未使用 SonoriUI、风格/persona 和图片，保留历史移植归属 | 审阅、QA、用户本轮授权 |
| 2026-10-12 | HANDOFF 成为唯一进度来源，STATUS 只指路；进展分级保持按智能体配置，不新增全局只放提示音；本分支开 PR 后停止、不自行合并 | 精简过期规格与交接负担；保留 #9 用户真机门槛，审美工作先原型再实现 | [HANDOFF](HANDOFF.md)、[SPEC](planning/backlog/voice-app/SPEC-ui-v1.md) |
| 2026-10-12 | SON-10 将历史实测、本轮隔离复验及待用户项分列；只修多来源音频验收 fixture 的 M6 档位与误导 PASS 输出；以草稿 PR 交付、不合并 | 保留真实听音/来源/VoiceOver 的证据门槛；引用 PR #24 安装与登录项结果，避免重复安装或注销；不调用收费服务、不做商标及公开发布 | SON-10 矩阵、[issue #9](https://github.com/semantic-craft/sonori/issues/9)、[PR #24](https://github.com/semantic-craft/sonori/pull/24)、本轮用户明确范围与补充要求 |
| 2026-10-12 | PR #22 被另一端先行合并后不重复操作；增量通过 PR #23 合并，依用户明确授权替换本机旧 App 并验真实登录项，最终恢复关闭 | 避免并发重复；保留旧包和日常数据，已验证注册/移除/重开读回/关闭后退出，注销桌面由用户择时完成 | [PR #23](https://github.com/semantic-craft/sonori/pull/23)、本机证据 |
| 2026-10-12 | 依本轮用户授权复核修补 PR #22，准备通过后合并并实际安装、验证登录项；保留旧包，新增来源/凭据隔离而登录项真实的安装验收模式 | 已修登录项刷新残留旧提示；避免实际安装验收自动接入日常来源或凭据，注销桌面由用户择时操作 | [PR #22](https://github.com/semantic-craft/sonori/pull/22)、QA、本轮用户明确请求 |
| 2026-10-12 | PR #21 固定 head f1511d9 复核后 squash 合并 bcd014f；沿同一独立 clone 新建 SON-09 分支，入口确认无其他执行者 | 用户明确授权复核通过即合并并推进安装引导；规范轴无硬违反、规格轴无阻断，真实摘要质量/听感继续留 #7 | [PR #21](https://github.com/semantic-craft/sonori/pull/21)、[#8](https://github.com/semantic-craft/sonori/issues/8) |
| 2026-10-12 | SON-09 复用来源确认、系统声音与持久收件箱；只以所选智能体在确认试听后收到的 live 回报完成引导；登录项回读 SMAppService，失败不退出卸载；本轮产出 preview ZIP，release 打包必须验证 Developer ID、公证票据及 Gatekeeper | 历史补收不能冒充首条新回报；声音保存检查朗读语言兼容，忙碌拒绝的试听不能开放确认。无需 Xcode 的运行产物与全新账号真实验收分开；不代办签名身份、不安装、不关闭 #8 | SON-09 QA、[安装说明](INSTALL.md) |
| 2026-10-12 | 沿原 M6 工作区完成工程复验、提交并开 PR，不合并；真实模型质量与用户试听仍保留 #7，PR 不自动关票 | 用户当前明确授权接手收尾并避免重复；原会话已停止。当前 Git 与原生宿主限制已解除，无产品改动即可通过 123 XCTest（8 跳过）、46 Swift Testing 与 PID 55536 的 47/47 原生检查，保留历史失败日志 | [#7](https://github.com/semantic-craft/sonori/issues/7)、M6 QA |
| 2026-10-12 | M6 在入队时固定两档、提示音与首条需求；原创 10 个本地 PCM，同部门前 10 位错开；摘要独立页保留显式 bot 覆盖，翻译失败仍停播。当前只交付工作文件，不创建虚假完成 PR、不关闭 #7 | 定向 65 项（3 跳过）0 失败、打包通过；全量 AppKit/音频与隔离启动未通过，`.git` 只读导致 fetch/提交不可用；保留 #20 文档更新和本轮失败证据，真实质量与听感待真机 | [#7](https://github.com/semantic-craft/sonori/issues/7)、M6 QA |
| 2026-10-12 | PR #19 复核无阻断，远端已 squash 合并为 `2e80375969324bce44121f7272dd183304152a7e`，#18 已关闭；更新主线状态，下一项 M6 #7 | 固定 head `817b14f` 的规范轴与规格轴独立复核均通过，#18 九项具备实现及适用证据；沿用该版本 112 XCTest（8 跳过）、46 Swift Testing、PID 46030 的 42/42 原生结果，保留先前搜索焦点失败，不宣称重新测试。远端合并发生于 14:20:25，本轮不重复合并；真实来源继续留开放的 #9 | [PR #19](https://github.com/semantic-craft/sonori/pull/19)、[#18](https://github.com/semantic-craft/sonori/issues/18)、QA、本轮用户复核合并授权 |
| 2026-10-12 | 复用 PR #19 完成 #18 九项 M5 修补；扫描与轮询解耦，错误详情仅 private 日志，非主线程 keyDown 放行，历史收为两栏；不做 M6、不合并 | 条目 1–4 均有注入边界下的适用回归，Cursor 用读取计数，慢扫描用门闩与模拟 18 秒实时排队验证。真实来源已列在开放的 SON-10 #9，仍未验收；下一项 M6 #7 | [#18](https://github.com/semantic-craft/sonori/issues/18)、[PR #19](https://github.com/semantic-craft/sonori/pull/19)、QA |
| 2026-10-12 | PR #17 在本轮验证期间被其他操作合并，#6 被关闭；审查修复另建[PR #19](https://github.com/semantic-craft/sonori/pull/19)，不改写历史、不撤销他人操作 | 远端 #17 于 14:03:31 合入 `2867efe`，#6 于 14:04:16 关闭，均非本会话执行。受验修复 `a2f94a9` 原样移植为 `d29d04c`；真实验收缺口继续保留，补丁不合并 | [PR #17](https://github.com/semantic-craft/sonori/pull/17)、审查验收 |
| 2026-10-12 | PR #17 审查修复停读的两处异步边界，并按文件名统计 Grok 账号、按固定名册列出尚无 transcript 的直接 bot；Cursor 保留规格中的 30 秒推定规则并缓存不变尾部至文件变化或 settling 截止时间；多选确认冻结身份和路径，恢复 Yobiru 专用入口 | 旧实现可在断开后读取旧快照连接、关闭后从指纹阶段继续正文读取；另一账号缺名册会被漏计，缺 transcript 的 bot 无候选。新增 fixture 回归，不读取真实来源，不合并、不关闭 #6 | [PR #17](https://github.com/semantic-craft/sonori/pull/17)、审查验收 |
| 2026-10-12 | M5 [PR #17](https://github.com/semantic-craft/sonori/pull/17) 提交供审查；原生检查 42/42 与 fixture 测试通过，真实来源门槛仍保留，#6 不自动关闭 | 历史播放条移除后暴露 Emoji ⌘Space 对 ⇧⌘Space 的匹配冲突，采用 App 内精确修饰键路由，仍要求播放状态变化；搜索也走实际事件队列并验证焦点。XCTest 103 项（8 跳过）、Swift Testing 46 项，独立 PID 99623 通过，不将模拟数据当作真实来源验收 | [#6](https://github.com/semantic-craft/sonori/issues/6)、本轮证据 |
| 2026-10-12 | M5 采用候选发现后显式确认；自动发现默认关闭，同稳定身份跟进文件轮换，新会话另行确认；Grok 首次确认固定 scope，多账号拒猜；Cursor 仅指定 transcript 路径且末条 assistant 静止 30 秒，完整无 LF 也接受 | 保留身份和账号边界，停止来源时取消扫描并拒收过期结果，首次/恢复静默。来源配置移入设置，历史仅列表与详情；旧摘要入口留通用页，不抢做 M6。所有代码与文档只经功能分支和 PR；真实四来源无本轮授权，保留待用户验收，审查和必要验收前不合并、不关闭 #6 | [#6](https://github.com/semantic-craft/sonori/issues/6)、M5 验收、2026-10-12 用户经入口协调的限定授权 |
| 2026-10-12 | 界面修整 PR #15 已 squash 合并为 `c0a086af1528f4d80de621d56ef07b2079d01390`，#13 已关闭；下一项 M5 #6，再按 M6 #7 → SON-09 #8 → SON-10 #9 推进 | 同值 @Published 通知是已复现的场景图重入原因：赋值前去重，开窗分轮并复用、reopen 延后；最终代码构建/全量测试/打包通过，PID 63139 的 34 项原生检查全 true。真机试听继续留 #9，不扩展本次交付 | [PR #15](https://github.com/semantic-craft/sonori/pull/15)、验收清单、[M5 #6](https://github.com/semantic-craft/sonori/issues/6) |
| 2026-10-12 | PR #15 已达到本次原生验收门槛，执行用户授权的 squash 合并；真实试听仍留 SON-10 #9 | 最终代码 `7858cb6` 标准 build/test/打包通过，独立 PID 63139 新生成 JSON 的 34 项 checks 全 true，包含窗口复用；早前失败不再代表最终版本 | [PR #15](https://github.com/semantic-craft/sonori/pull/15)、最终证据 |
| 2026-10-12 | 同值判断移到 @Published 存储赋值之前；开窗按稳定 ID 复用，策略切换、创建与激活分主队列轮次执行，期间按 ID 防重入；reopen 延后且仅首次注册闭包 | 旧 didSet 虽阻止策略副作用，100 次同值回写仍触发 200 次通知并使场景图失效。只修发布边界后栈溢出消失；异步开窗作为额外保护。冒烟用稳定窗口 ID、有界等待和真实物理键码，保留状态断言 | [PR #15](https://github.com/semantic-craft/sonori/pull/15)、验收 |
| 2026-10-12 | PR #15 保持开放，#13 不关闭；界面修整继续阻塞 M5 | 修复 `471a288` 已提交推送，正常宿主 build/test/打包均通过，但隔离进程 48366 打开阵容仍栈溢出、无 smoke JSON；遵循本次用户“失败写清原因，不合并”指令，不以单元测试代替原生验收 | [PR #15](https://github.com/semantic-craft/sonori/pull/15)、本次验收 |
| 2026-10-12 | UI 修整采用 Settings 工具栏双面板；面板与菜单栏开关存 UI 偏好，隐藏菜单栏时保留 Dock；筛选用枚举，可用音色与锁定服务商分开展示，当前音色保留绑定语言；来源徽标只复用既有 readyPaths；补充：偏好同值回写和激活策略均须幂等，Esc 仅由侧栏处理，reopen 保存并直接调用 openWindow（含早到事件） | 优先保证可发现入口、键盘访问与可测展示逻辑，不变更 inbox 格式，不提前实施 M5/M6；修复 MenuBarExtra KVO 回写导致的栈溢出，并用副作用计数与同步回调覆盖回归；当前宿主验收和 Git 写入仍受限，未宣告交付 | [#13](https://github.com/semantic-craft/sonori/issues/13)、[PR #15](https://github.com/semantic-craft/sonori/pull/15)、验收记录 |
| 2026-10-12 | 并行的 Codex 会话改用 `~/Projects/sonori/.worktrees/<名称>` 下的**独立 git clone**（`.git` 在工作目录里），不再用 `git worktree` | `git worktree` 的元数据放在主仓库 `.git/worktrees/` 下，超出 Codex workspace-write 沙箱的可写范围，导致文档和界面修整两个会话都无法 `git add`、开 PR。用独立 clone 后，Codex 能自己提交、推送、开 PR；`.worktrees/` 已写进主仓库的 `.git/info/exclude`，不会被提交 | 会话 01a12e11、01a12e1a 的最终回复；L-0003 补充建议 |
| 2026-10-12 | 用户把开发工作委托给 Bot：方向定下后不再逐项请用户确认，改为在本台账记录；每个 PR 都要同步更新 `docs/STATUS.md` 和本文件 | 减少打断用户；决定可追溯 | 图灵 t389u |
| 2026-10-12 | M4（PR #11）不等用户真机试听，直接合并；韩语和 Grok 的人耳试听标为「待真机」，放到 SON-10 发布验收时补 | 构建和测试已全部通过，改动可回退；用户明确表示不必等确认 | [PR #11](https://github.com/semantic-craft/sonori/pull/11)、[#9](https://github.com/semantic-craft/sonori/issues/9)、图灵 t388u |
| 2026-10-12 | UI 审查结果分批处理：文档（AGENTS.md / README / STATUS）马上做；界面修整（P1-1、P1-3、P2-5、P2-6、P2-7）排在 M4 之后、M5 之前；P1-2、P1-4 并入 M5；P2-8、P2-9 并入 M6；P3（本地化、拆文件）放到 M6 之后 | 避免和正在做的里程碑改同一批文件；先补给 agent 看的说明，后续会话可以直接照着规范来 | UI 审查报告（Bot 工作区 `audit/ui-audit-20261012.md`）、图灵 t387s1613（11:03 回答「按推荐分批，文档现在做，界面 PR 排在 M4 后」） |
| 2026-10-12 | 实现类 Codex 会话统一用 gpt-6-astra、推理强度 medium | 用户指定 | 图灵 t383u |
| 2026-10-12 | 派活方式：Bot（图灵）先按 L-0003 在 Codex 桌面建一个空会话、命名、释放写锁，再通过 Yobiru 把提示词发给 Helios 的 Codex 入口会话，由入口转交并开跑；不再走预填链接、等用户手动发送 | 用户要求直接发，不用自己按发送 | 图灵 t378u（「走yobiru帮我直接发」）、t380u |
| 2026-10-12 | Codex 全局配置：`[sandbox_workspace_write] network_access = true`（10:47）；`approval_policy = "never"` 加 `sandbox_mode = "workspace-write"`（10:53）。属于全局设置，不只对本项目生效 | 让 Codex 能自己 fetch、push、开 PR，不必每次弹审批。用户级配置不支持按项目设置联网；放仓库内 `.codex/config.toml` 又会改动仓库 | 图灵 t381u（「放宽到可联网」）；`~/.codex/config.toml` 中的注释；备份文件 `~/.codex/config.toml.bak-20261012-sonori-net` |
| 2026-10-12 | Grok TTS 按 xAI 官方文档接入：`POST /v1/tts`，参数 `text`、`voice_id`、`language`；单次请求最多 6 万字符；音色列表用 `GET /v1/tts/voices` | 以官方文档为准，不凭印象实现 | [SPEC §3](planning/backlog/voice-app/SPEC-ui-v1.md)、docs.x.ai › Text to Speech（2026-10 查阅）、[PR #11](https://github.com/semantic-craft/sonori/pull/11) |
| 2026-10-12 | 分 6 期交付，每期一个 PR，只用 squash 合并，不 force push：M1 外壳 → M2 阵容 → M3 播放与服务商 → M4 Grok + 韩语 → M5 来源 → M6 两档提示与摘要；旧票 SON-01～10 改为对应到这些里程碑和 GitHub issue | 每期范围小、能单独验收，也方便回退 | [SPEC §8](planning/backlog/voice-app/SPEC-ui-v1.md)、[PR #10](https://github.com/semantic-craft/sonori/pull/10)、issue #5～#9 |
| 2026-10-12 | 规格里 5 个待定问题全部采用推荐答案：① 里程碑判断 = `★` / `[里程碑]` / `milestone` 关键词，或该 bot 开了「每次全文朗读」；② 只常驻菜单栏，没有 Dock 图标；③ Cursor 只读 agent-transcripts，不改 hooks；④ 摘要附上会话第一条用户消息，截断到 2000 字；⑤ 用私有仓库 semantic-craft/sonori，Edge TTS 改动并入 PR #1 | 用户全部采纳推荐 | [SPEC §9](planning/backlog/voice-app/SPEC-ui-v1.md)、[PR #1](https://github.com/semantic-craft/sonori/pull/1) |
| 2026-10-12 | 界面方向定为 A + B：A 菜单栏极简骨架，加上 B 的阵容卡片墙；C 浮动 HUD 暂缓 | A 打扰最少，B 管理多个 bot 最直观；C 的价值可以后面再验证 | prototype/ui-directions/、[SPEC §2](planning/backlog/voice-app/SPEC-ui-v1.md) |

SON-09 本轮交付：[PR #22](https://github.com/semantic-craft/sonori/pull/22)，实现提交 `ea9f2bc`；工程与隔离验收通过，#8 保留真实安装、来源、登录项及签名公证验收。

## 2026-10-13 开发版改为进程内读取 Grok key

exec 启动器会改变 pid 版本，macOS 27 的 MenuBarAgent 因此拒绝创建状态栏项（菜单栏无图标）。开发包不再替换 CFBundleExecutable；Sonori 读取 DevelopmentEnvironment.plist，自行运行 `direnv export json`，只取 XAI_API_KEY 放入内存，失败时为空且不回退钥匙串。

## 2026-10-13 开发版用固定身份签名，钥匙串条目归 App 所有

- **原因**：开发版每次重建都用 ad hoc 签名。ad hoc 的指定要求就是 cdhash，每次构建都会变。另外，供应商密钥条目是用 `security` 命令行写入的，访问控制和分区归 `security` 工具。两者叠加，钥匙串每次读取都弹出“Sonori Agent Voice wants to access … com.sonori.agentvoice.voice.*”，点了“始终允许”到下次重建也会失效。
- **决定**：
  - `scripts/build-development-app.sh` 改用钥匙串里第一个 “Apple Development” 身份签名（可用 `SONORI_DEV_SIGN_IDENTITY` 覆盖），找不到身份时退回 ad hoc 并给出警告。指定要求从此固定为 `identifier "com.sonori.agentvoice" and anchor apple generic and certificate leaf[subject.CN] = "Apple Development: …"`。
  - `KeychainVoiceCredentials.read` 第一次读到别的工具写入的条目（标签不是 `Sonori`）时，会删除后以 App 自己的名义重建：标签为 `Sonori`，可访问性为 `WhenUnlockedThisDeviceOnly`。重建后条目归团队签名的 App 所有，以后重建也不再弹窗。没有放宽任何访问限制。
- **代价**：每个旧条目在迁移那一次仍可能弹一次窗。重建条目要先删后加；万一加失败，密钥要从 1Password 重新导入。
- **验证**（2026-10-13）：
  - 连续两次构建，指定要求完全相同。
  - 条目迁移后，又重建、重装并重启，打开“声音与摘要”，屏幕上没有出现 SecurityAgent 窗口。
  - Gemini、MiniMax、千问、豆包都显示“已保存”。

## 2026-10-13 安装与验收收尾定向注销构建入口

用户要求解决多个同名 App。普通构建、开发复制、安装与历史回滚复用同一 ID，LaunchServices 可保留多个入口。新增精确路径收尾脚本并接入两个构建脚本；不删除 App、不批量扫描历史工作区、不重置 LaunchServices/TCC、不改签名或凭据。安装和验收结束显式指定日常路径，正在运行的测试包保留；安装收尾返回待处理状态，构建钩子仅提示而不把构建标为失败。主目录先规范化，仍拒绝指向其他位置的输出或安装包软链。PR #63 的 Apple Development 为预期设置，不因去重更换。依据：本轮应用清理授权、现有 build-development-app.sh 的双输出流程及 INSTALL 的单一日常安装约定。

本次 PR #65 收尾按用户明确的项目正常提交、推送、检查通过后合并授权执行 squash 合并；该次授权优先于一般“不合并自己的 PR”约定，不改变仓库常规规则。不部署、不重建当前 App、不更改权限，活跃验收入口等待自然退出。

## 2026-10-13 PR #65 P2：收尾失败仅告警

[自动评审](https://github.com/semantic-craft/sonori/pull/65#discussion_r4256601765)指出注册收尾失败会经 `set -e` 污染构建结果。本次仅在两个构建脚本的 cleanup 调用处添加告警条件；不把整个构建放入忽略错误的条件，不改变 cleanup 脚本的失败关闭策略或非零错误状态，不吞真正编译/签名/验签失败。用户已授权此原范围回归修复、AGY只读评审、正常PR合并与回复原评论；不重建/部署当前App，不改权限，不新建监控。

## 2026-10-13 外部来源格式变化要容忍、文件移动要追踪；新增 Grok Build

- **原因**：Cursor 在 transcript 里加了无 `role` 的 `turn_ended` 行，Codex 会把结束的 rollout 移到 `~/.codex/archived_sessions/`。旧实现把两者都当永久失败，且「任一连接失败 → 平台出错」放大了影响。
- **决定**：解析器跳过未知记录类型（仅无法解析的完整行仍算坏数据）；Cursor `turn_ended` 作为本轮结束信号，报告 ID 只计消息行以免重复。Codex 文件消失时按同名查归档目录并改写连接路径，找不到则 `.ended`。平台汇总只在没有任何可用连接时才「出错」。新增 Grok Build 来源，只读 `chat_history.jsonl` 与 `summary.json`，不读 auth/配置/搜索库；行内无时间戳，用 UUIDv7 会话 id 的时间作稳定 `occurredAt`。
- **代价**：Grok Build 的 `occurredAt` 是会话开始时间而非回报时间；`.ended` 连接保留在收件箱，由用户在设置里断开。
- **授权**：用户本轮明确授权读取本机 `~/.codex`、`~/.cursor`、`~/.grok` 会话数据做诊断（不读凭据），并授权检查通过后 squash 合并本 PR、重建并重启 dist/Sonori.app；该授权仅限本次，不改变常规规则。

## 2026-10-13 新增来源默认关闭，迁移不得偷偷开启

- **用户规则**：「新增来源默认关闭，旧配置升级时也保持关闭；只有你主动启用 Grok Build 后，才扫描、接收和播报。」
- **原因**：PR #67 新增的 Grok Build 沿用「未停用即启用」，升级后立即自动接入了 94 个会话。
- **决定（迁移策略：老平台白名单）**：`SourceKind.legacy = [codex, antigravity, grok-bot-cache, cursor]`（Yobiru 走原有 `yobiruEnabled`，不变）。白名单内平台照旧「不在 `disabledSources` 即启用」；白名单外（Grok Build 及以后新增）必须出现在新字段 `enabledSources` 才启用。`enabledSources` 为可选字段，旧 inbox 缺失即视为空，所以升级后 Grok Build 关闭、老平台不变。白名单写死、只减不加。
- **为什么不用「已有连接即启用」**：本机升级时 Grok Build 已有 94 条自动接入的连接，按此规则会把它判为启用，正好违反用户规则；白名单不依赖数据状态，可测且确定。
- **既有 94 条连接**：保留不删。平台关闭即为 `.disabled`：不轮询、不扫描、不手动接入；`InboxStore.receive` 另加一道闸，关闭平台的回报不进朗读队列。用户在设置里打开即恢复，完全可逆。
- **界面**：设置页沿用每平台的「接收」开关（即总闸），从未启用的新平台显示「未启用 · 打开后才扫描和接收」；阵容侧栏显示「未启用」，用户主动关过的显示「已停用」。
- **授权**：用户授权本 PR 检查通过后 squash 合并、用固定开发者证书重建并重启 dist/Sonori.app；仅限本次。

## 2026-10-13 关闭平台的说话者不进阵容

用户要求：未启用或已停用平台的说话者不出现在「全部」和任何成员列表，「全部」计数不含它们；侧栏平台行照旧显示状态与数量，点进去只给空状态提示（「未启用 · 在设置里打开」）。实现为 `AppModel.lineupAgents()` 统一过滤（数据不删，打开即恢复）。用户授权本 PR 检查通过后 squash 合并并重建重启 dist/Sonori.app；仅限本次。

## 2026-10-13 两个窗口统一用系统 toolbar

阵容的标题和人数改用 `navigationTitle`/`navigationSubtitle`，搜索框移进 toolbar，去掉了自绘的灰色搜索带；设置窗口也改成 unified toolbar 样式（Settings 场景默认的偏好设置样式是两行）；两个窗口都在侧栏列上隐藏侧栏切换按钮。新增 `--open-settings` 参数，只用于 QA 截取窗口外观。用户授权本 PR 检查通过后 squash 合并，并重建、重启 dist/Sonori.app；仅限本次。

## 2026-10-13 摘要服务加千问 Qwen 3.8（中国区），做法对齐 VibeBuddy

用 DashScope 中国区的 OpenAI 兼容接口，模型 `qwen3.8-flash`，并按 VibeBuddy 显式发送 `enable_thinking:false`。这些专有字段只发给千问自己的地址。千问摘要可以沿用千问语音保存在钥匙串里的同一把密钥。另加 `--summary-acceptance <provider>` 参数，只用于 QA，一次性做真实验收，不写收件箱，也不改用户的摘要设置。用户授权本 PR squash 合并、重建、重启，以及读取 Sonori 自己钥匙串里的千问密钥做一次真实调用；仅限本次。


## 2026-10-13 恢复两个窗口的侧栏切换按钮

PR #70 删掉侧栏切换按钮超出了用户要求。现在恢复 NavigationSplitView 自带的 sidebar toggle。灰底的根因是整窗套了 `RegularButtonStyle`（`.bordered`），它连带改了 toolbar 里的系统按钮；改为只套在侧栏和详情列上。另比较过自绘 `.navigation` 按钮，外观和位置不如系统自带的一致，没有采用。PR #70 的对齐结果保留。用户授权本 PR squash 合并、重建、重启；仅限本次。

## 2026-10-13 摘要朗读加播报风格，对齐 VibeBuddy

照搬 VibeBuddy 的 `VoiceStyle`：人设音色、各厂商的发音指令和摘要语气改写这三项一起用。OpenAI 加了 `instructions`，Grok 用官方 `speed`，Edge 用 SSML prosody，这三项比 VibeBuddy 多。风格按说话者保存，存在 `VoiceProfile.style` 里（可选字段，旧数据不受影响）。摘要的人设措辞只临时加进 prompt，不写盘。另加 `--style-audio-acceptance`，只用于 QA。用户授权本 PR squash 合并、重建、重启，以及用 Sonori 钥匙串里已保存的语音密钥做一次真实试听；仅限本次。

## 2026-10-13 · 说话者按平台合并（PR feat/platform-speakers）
- Codex、Cursor、Grok Build、Antigravity CLI、Yobiru 各只有一位固定说话者（`AgentIdentity.platformSpeaker(source)`，scope `platform`）；只有 Grok Bot（`grok-bot-cache`）按 Bot 分说话者。
- 说话者一层同时持有音色和风格（`VoiceProfile.style`），以及里程碑规则、朗读设置、提示音；会话朗读时经 `resolvedProfile` 从所属说话者取这些，名字仍是会话自己的。
- 迁移 `ensurePlatformSpeakers()` 在 AppModel 启动时运行，只追加说话者，不删除、不改写会话级数据；会话在抽屉「会话 · N」下列出。计数按说话者算（Codex 显示 1 位）。
- 未迁移的存储（只在测试里出现）保持旧的按会话行为，所以迁移是显式开关。
- 本轮授权：合并、重建、重启（用户 2026-10-13 指示）。

## 2026-10-13 · 平台说话者显示最新回报
- 平台说话者那一行的时间取它名下所有会话里最新的一条回报（悬停显示标题）；会话自身的最新时间不变，Grok Bot 不合并。本轮授权合并、重建、重启。

## 2026-10-13 · 抽屉直接列出会话
- 平台说话者抽屉直接列出最近 8 个会话（按最新回报排序），其余收在「其余 N 个会话」里；原先整个列表折叠，辅助功能无法展开，用户也看不到。

## 2026-10-13 · 阵容窗口侧栏与标题区
- 计数没对齐的根因：平台行右侧有一个只在悬停时出现的 ⓘ 按钮，透明时仍占布局宽度，把数字往左挤；「全部」行没有这个按钮，所以数字靠右。跟是否选中无关。现在侧栏行的悬停按钮浮在行上（overlay），不占布局宽度，所有行的数字落在同一条右边线上。
- 标题区：窗口工具栏底板设为隐藏（`.toolbarBackground(.hidden, for: .windowToolbar)`）。窗口变成当前窗口时，不透明的底板会越过侧栏分隔线、盖住侧栏名字。
- 阵容行在名字下面加一行副标题，内容是最新回报的摘要或首行；平台说话者取它名下所有会话里最新的一条。
- 本轮授权：合并、重建、签名，并替换 `~/Applications/Sonori.app`。

## 2026-10-13 · 合并草稿 PR #64
- 用户要求把所有未合并的 PR 都用 squash 合并。#64（MiMo TTS 与 SON-10 实机验收记录）合并前先并入 main 解决冲突；之前「#64 不合并」的约束由用户解除。

## 2026-10-13 · 版本 0.3.0
- 默认版本号 0.2.0 → 0.3.0，build 2 → 3。tag `v0.3.0`，GitHub release 的说明取自 `docs/releases/v0.3.0.md`。

## 2026-10-13 · 补合 SON-09 遗留推送
- PR #24 合并后又推了一条文档提交（用户选择稍后再验注销后自动启动），当时没有合并。现补进 main。

## 2026-10-13 · 陌生用户可用性（P1/P2）
- 首次引导：第一步列出每个平台的会话目录和「未检测到会话」状态；没有任何来源也能进入第二步、试听系统声音，再「稍后接入平台」。试听用临时说话者，不写入阵容。
- 开发版隔离：1Password/direnv 凭据、Grok 只认 `XAI_API_KEY` 的逻辑与文案只在 `DEBUG || SONORI_DEVELOPMENT` 下编译。开发版脚本用 `-DSONORI_DEVELOPMENT` 在 `.build/development` 单独构建，不再覆盖 `dist/Sonori.app`。选编译条件而不是单独 target：改动小、测试（debug）仍能覆盖开发逻辑。
- 发布检查：`package-distribution.sh` 除拒绝 `DevelopmentEnvironment.plist` 外，还拒绝可执行文件里含 1Password/开发凭据字样的包；`scripts/test-package-distribution.sh` 覆盖两条。
- Edge TTS 失败时，即使该声音未开启「允许备用声音」，也改用同语言系统声音，并在阵容状态栏显示橙色提示、在历史记录备用原因。理由：Edge 是无密钥的非官方兜底，失败时静默等于无 key 用户完全听不到。
- 签名与公证（P0）本轮不碰，需要用户的 Developer ID。
- 本轮授权：开 PR、测试通过后 squash 合并；重建开发版、用 LQAVR62TK2 签名并替换 `~/Applications/Sonori.app`。

## 2026-10-14 · 关闭 PR #81，拆成 Mac 单页和手机两份规格
- 07:50 方向：Sonori = VibeBuddy 桌面版去掉会话面板；接收、hooks、摘要全部保留。
- Mac 只放一屏：各来源接收状态、最近播报、错误一行原因；不放会话列表。见 mac-board.md。
- 会话进度按「事」卡片放到手机，手机只看、没有声音，由 Google agy 开发。见 phone.md。
- 额度在 Mac 收集（Codex、Cursor、Qwen、Gemini），只在手机显示；Mac 隐藏开关默认开，低于 10% 语音提醒一次。
- 诊断文件给其他 agent 读：固定路径、版本化、只读、两边视角、不写死主机名。
- 摘要 Qwen 为主，出错才用 Gemini，不并行。每个 bot 固定一个声音；人设清甜、微醺，含蓄。
- Sonori 只接收和播报，不给 agent 下命令；不支持 Claude。
- PR #81 不合并，有用部分搬进上面两份文档；分支保留。本轮授权：开 PR、squash 合并、关闭 #81。


## 2026-10-14 · Mac 里程碑 1：完成事件、串行备用与手机契约

- 来源：入口核实的用户 Qwen 主力/Gemini 失败备用决定；08:20:43–08:21:08 两种语气与委婉措辞；08:31:16 手机规格；09:45:23 继续完整 App；本轮 tracked request `44b8018a9de47575`。仅新分支/PR，不合并。
- OpenCode 当前已为 2.0.28，V1 插件不可直接执行；新增 V2 原生事件入口，安装默认 V2，显式 V1 选择保留。独立 CLI 验收隔离后台端口；用 stable assistantMessageID 去重。旧 1.18.34 超时不冒充已复验。
- 千问选择官方地址时仅失败后串行备用 Gemini，一家成功即停止；取消不备用，其他手选服务不备用。可关闭备用，专用 key 优先、否则使用 Sonori 自有 Gemini 语音 key。无凭据复制或本轮在线验收。错误结果不缓存以保证手动重试重新试主服务；历史保存备用原因。代价是双失败最长约两次请求时间，不引入并行竞速。
- 简短/详细和清甜/微醺是显示与提示词调整，保留 rawValue 做无损兼容；中英日措辞不年龄化、不露骨，风格不改变事实。
- 手机 API 本轮仅契约与 mock：LAN HTTPS + 二维码 TLS 指纹 + 一次性码换设备 token；Mac 可撤销，APNs 明确依赖 Apple 网络服务，无自建云中转。恒推是待决/阻塞候选策略，不承诺绕过 iOS 通知权限。不实现任何端口或实际 APNs。
- 证据与限制：QA。真实 CLI 与插件已测，模型/音频替身结果和在线/人耳验收分开。

## 2026-10-15 不接入 Fish Audio，改用已接好的 Grok TTS

#95 方案获批后，又比较了价格和改动量，最后决定不接 Fish Audio Drama 3。云端朗读用 Sonori 已经接好的 Grok TTS（$15/百万字符，支持 `zh`），Edge 继续作免 key 兜底，兜底链路不变。理由：用 Grok 不用新增服务商；中文按字计费比 Fish drama-3 便宜约一半（Fish 按 UTF-8 字节计费，$10/百万字节）。另外补了试听样句和命令：grok-edge-listening，尚未运行，中文听感未确认。来源：[#95](https://github.com/semantic-craft/sonori/issues/95) 和[定价对比评论](https://github.com/semantic-craft/sonori/issues/95#issuecomment-6173926255)；用户本轮授权本 PR squash 合并。

## 2026-10-15 新增 `--listen-samples` 试听参数

照 #95 后续的最轻做法加了这个参数：用现有的 Grok（eve）和 Edge（晓晓）合成器把文件里每一行样句各合成一遍，存成 mp3。Grok 的 key 读 Sonori 自己的钥匙串条目；运行这个参数本身就算同意外发，所以不弹 Edge 的确认框。复用隔离模式，不播放、不写收件箱、不改设置。验证只用 stub，没有发真实合成请求。用户本轮授权 squash 合并。

## 2026-10-15 · 不做 Mac 单页看板；额度提醒先接 Codex；版本 0.4.0
- Mac 只保留 #85 状态面板；mac-board.md 中一屏看板、诊断文件与 M1–M6、M9、M10 标为「不做」。理由：与「去掉会话面板」的精简方向一致，会话进度归手机。
- 额度提醒：低于 10% 系统语音提醒一次，回到 10% 及以上才重新武装；未知读数不提醒也不重新武装；勿扰期间跳过；隐藏开关 `quotaAlertsEnabled` 默认开。只有 Codex 有本机只读数据源（会话日志 `rate_limits`），其余三家记未知。代价：Cursor/Qwen/Gemini 低额度暂时不会提醒。
- 构建脚本默认版本改为 0.4.0（build 4），只改默认值，最轻。

## 2026-10-15 · 播报摘要压到约 100 字
- 千问与 Gemini 共用同一提示词：约 100 字（念 20–25 秒），中日韩硬上限 150 字、字母语言 600 字符；超限按 invalidOutput 处理，千问超限会触发 Gemini 兜底，双失败读原文。
- 必留要点：做了什么、结果（含失败/未验证）、是否需要用户处理；智能体名称由朗读前缀 `spokenText` 加上，摘要里不重复。
- 缓存键升为 report-editor-v2，旧的长摘要不复用。翻译模式长度不变。


## 2026-10-15 验收状态拥有完整生命周期

用户授权修复跨项目排查发现并清理 Sonori 历史验收残留。新隔离会话用 UUID 身份、内存偏好和带标记目录，StoreLease 保护活跃会话；退出清理、下次隔离启动回收硬中断遗留。保留显式数据目录与 smoke 证据，不处理正式数据、签名、权限或钥匙串。注册收尾对独立资源继续执行并最终返回首个错误。旧 PID 路径和开发中间版本的持久偏好不自动纳入新回收器；本轮历史清理只按核实清单处理。新回收器只回收正式交付的内存偏好会话，不重建真实 UserDefaults 客户端。


## 2026-10-15 · 菜单栏统计待播放；历史支持全部已读

- 用户明确要求菜单栏显示待播放数量、历史加入「全部标为已读」。菜单栏复用 `PlaybackController.pendingCount`：排除当前播放项，暂停仍统计等待项，零条隐藏数字；紫色状态点及辅助功能文案同义更新。
- 未读总数移到历史界面，批量操作覆盖所有已保存回报，不受平台、搜索、筛选和最近 50 条限制。无未读时按钮禁用；点击一次持久保存所有已读标记，不自动取消排队或改写播放结果。之后收到的回报仍未读，单条标回未读仍可用。
- 不迁移、不清空用户的既有未读记录；只在用户点击时执行批量标记。基于最新 main 的独立 clone 交付分支/PR，保留原工作区未提交改动；遵循项目不自合并、不安装的边界。


## 2026-10-15 · 开发、验收与安装使用统一生命周期入口

- 用户要求根治同名入口复发，保持当前 0.4.0、配置和数据，验证后仅开 PR。
- 根因：构建时注销早于验收启动；手工启动、其他工作区和临时目录不在旧收尾脚本范围内。同名手机模拟器包也曾注册，但不属于本 Mac 仓库的构建流程。
- 验收使用复制后的 Sonori QA 包，独立 UUID bundle ID，强制内存凭据与临时数据；不再把 run-development 作为真实凭据启动入口。日常包和固定签名保持原义。真实服务专项验收仍需单独授权。
- 正常退出与信号收尾由包装进程负责；子进程继承锁，包装进程被强杀也不能回收活跃 App；未注册入口视为已清理，其他注销失败保留记录。
- 安装默认只预览；只有 --apply 才执行，拒绝运行中的目标及源包。旧包先压缩并检查 ZIP，再暂存、验签、替换和注册；注册失败回退。不会自动启动、停进程、重签或修改配置。
- 不批量扫描或删除历史工作区、旧回滚目录和手机产物；任意手工打开副本仍可被系统注册。仓库支持的入口与回归门禁负责防复发，不声称永久禁止 macOS 注册任何副本。


## 2026-10-15 · PR #105 审阅后的防复发边界

- 两个标准安装位置不是并存选项；普通安装发现另一个位置已有包或软链即拒绝，不自动迁移或删除。
- 运行检查规范化请求路径与 ps 返回路径，覆盖 `..`、父目录软链，避免注销活跃源包。
- 独立会话和候选／旧包／源包清理继续尝试并保留首错；进程查询失败同样是未知状态，保留该资源，收尾不得覆盖原安装异常。
- 原生验收只接受启动后新建的 verification domain 与 PID 同时匹配且非空、无 failed 的报告；跳过仍明确报告，不算通过。
- 本次用户明确授权修复、验证后合并 #105，不安装或更改现有 App/配置/数据；该授权不改变一般不自合并约定。


## 2026-10-15 · Grok 音色能力与朗读目标分开

- 用户要求日文 + Ara 不变；Grok 的单个目录语言标记不是能力限制。兼容判断显式识别 Grok 多语言；其他供应商保持原规则。
- 只在运行时 VoiceProfile 值副本解析显式朗读目标，pump、begin 和 preview 共用；不写回旧绑定，不迁移真实配置，不改变已入队 reading 快照或 original／voice 语义。
- UI 两处警告、引导及手选／预设采用同一 provider-aware 判断。动态目录使用当前目标或既有语言，不再固定 zh-CN。日文文本守卫继续阻止中文误译，不以备用音色掩盖失败。
- 本轮只提交 PR，隔离测试通过不代表真实 Grok 日文合成与听感通过；不安装、不合并。
## 2026-10-15 · ZCode Coding Plan 与 DeepSeek Harness

- 用户明确额度是智谱／Z.ai Coding Plan API Key 的 5 小时与周额度，不是 ZCode OAuth 登录套餐余额。按官方 quota/limit 契约计算；密钥由 Sonori 原生安全输入框接收、分区保存，测试只用替身。
- ZCode 使用原生 Stop 与 turnId；DeepSeek Harness 使用官方 V4 session/event、完成轮次和最终 text 块。新增来源默认关闭，启用后共用现有每平台音色、摘要、播放与持久去重。额度连接独立开启/断开，不借用第三方凭据。
- 社区已有监控/通知参考，但不把新插件称为成熟依赖；固定官方源码契约、随仓库交付轻量适配器。成本是上游 developer preview 变动需复核。
- 图标复用 ZCode 官方 Z（Apache-2.0，附许可与修改说明）和已有 DeepSeek CC0 矢量，不改 Sonori App 图标。详见 接入与证据。

## 2026-10-15 · PR #107 审阅与真实接入授权

- 用户明确要求本次修复验证后合并、安装、真实 ZCode/DeepSeek 接入和播报；此授权仅用于本任务，保留其他既有配置与工作。
- ZCode Stop 不是最终完成；接收端快速应答并最多等 10 分钟只读默认数据库最终 anchor，未知不播。DSH 由 sessions 服务注入、完成队列并发 4/等待 64。
- Coding Plan 提醒按持久化重置时间重新识别窗口，避免睡眠跨窗口后永不提醒。安装使用既有团队签名与有备份的生命周期安装入口。

## 2026-10-15 · 平台音色菜单实际卡顿

- 原生真实接入发现每个菜单项读取 selection 都重新枚举系统音色。平台页只在出现时抓取一次音色列表，菜单 binding 使用本次 body 的选中值；不在遍历中反复调用系统语音服务。系统新增音色在重新进入页面后更新。


## 2026-10-15 · Gemini CLI 退出来源列表

用户要求去掉 Gemini CLI；移除平台注册、专用 AfterAgent 解码、hook 来源和安装器选项，拒绝旧 gemini 来源请求。Gemini 摘要备用和语音供应商仍保留，Antigravity 路径保持原义；不删除历史回报，不改真实 hook 配置。无独立 issue，来源为用户本轮直接请求。头像当前源码与安装包 ICNS 一致，但用户 Dock 截图显示另一形象；候选选择与实际显示问题单独确认，不以资源一致代替视觉验收。
## 2026-10-15 · PR #108 审阅后合并授权

用户明确要求审阅、有问题修复、验证通过后合并。本轮仅同步主线的追加文档冲突，无新增行为修正；规范与需求审阅无阻塞，重新测试并生成独立 QA 证据。只 squash 合并，不安装或修改现有配置数据；真实日文 API 与听感保留待验收边界。


## 2026-10-15 · B/C/A 图标分工与安装授权

用户先确定 Mac/Dock 用 B、菜单栏用 C、手机版用 A，随后明确要求“接入应用……验证好后更新安装”。Mac 彩色图标与菜单栏不再强求同一发型；C 使用透明单色模板适应菜单栏前景，状态点逻辑不变。生成器固定读取选定原稿，避免重打包回到旧头像。Mac 安装版本 0.4.1 (5)，保留配置/数据和原签名身份，旧包由生命周期入口备份。手机版 A 与本机原稿同源，证据分别留在两仓库。用户随后明确授权实际显示验证通过后 squash 合并 Mac #112 与 iOS #7；未完成真实显示验收前不合并。
## 2026-10-15 · 复用 ZCode 客户端 Coding Plan Key

- 用户明确指定参考 zcode-acp 的客户端配置读取方案；“接口需要凭据”不意味着用户必须再次输入。新增客户端来源，首次设置默认选它；既有手动配置保持可用。
- 按当前官方 provider_config.json schemaVersion 1 支持明确的 api-key/access 与 api.baseUrl，旧 config.json 只在新文件不存在时使用。只读取这两份 provider 配置，不读取 OAuth token、账户凭据仓库或其他 App 钥匙串。源文件不改写，客户端 Key 不另存。
- endpoint 固定为所选区域官方 quota/limit；严格 HTTPS/host/port，多个不同 Key 不猜账号。当前机器 provider 列表为空，保留手动回退并如实显示缺失；不把 OAuth 登录额度余额混为 Coding Plan 5 小时/周额度。

## 2026-10-15 · Gemini 退役兼容清理

保留 Gemini 卸载专用目标，默认卸载一并清理旧版本 Sonori-owned AfterAgent；安装仍拒绝。避免移除来源时失去清理自身旧配置的能力。对应隔离验收改为三个受支持来源，Gemini 继续拒绝。

## 2026-10-15 · 优先复用 ZCode 登录状态

- 官方 aac4755 与安装版 3.15.3 的 credentials.json 保存加密 OAuth、账号身份和 project-key-location；provider 为空不能推断没有登录凭据。先前“无法直接复用”的结论由真实换证和额度 200 推翻。
- 仅加载所选区域个人账号及其 non-team、Coding Plan usageScene=1 的既有项目，固定管理主机和额度主机；不创建 Key，不修改存储，不用 OAuth JWT 直接代替项目令牌。短期令牌仅驻内存，每次刷新重新解析当前账号，前后身份改变丢弃结果。
- 不静默落到可能是另一账号的手动 Key。手动密钥保持在 Sonori 自己的钥匙串，可显式切回。客户端既有 API Key 路径仅在无账号登录时保留。团队套餐与尚无既有项目定位不猜选。

## 2026-10-15 · #113 文件来源监控状态所有权

- 将文件来源的发现、确认接入、开关、轮询、基线、退避与代际失效集中到 FileSourceMonitor。AppModel 只组合界面与播放，音色查询和 Yobiru 确认由调用侧注入；来源 module 不创建窗口、播放器或凭据。
- 复用现有读取 adapter 和 InboxStore 批量事务；保留默认关闭、稳定身份、首次/恢复静默、归档跟随及独立 Hook 推送，不迁移数据、不换 FSEvents。
- 代际检查覆盖重启基线和增量尾读后的恢复点；关闭来源还取消剩余批量指纹读取。两条门闩回归均先失败后通过，主要来源测试迁至监控 interface，保留应用集成验证。
- 按 implement 要求在当前分支提交；交付独立 PR，不自合并、不安装。构建/全量离线测试及隔离 App 结果见 QA，原生焦点跳过与真实来源/声音未验收分别保留。

## 2026-10-15 · #116 重启验收的记录边界

按用户要求补记额度刷新、两家真实播报及配置保留。交接入口以本轮已安装 App 的新 PID 和新回报为准，历史「客户端 provider 为空」不再作为登录不可复用的当前结论。手动 Key 查询验证后恢复登录优先，声音配置保留。区分 App 重启与电脑重启、正文 played 与人耳听感；证据集中在 ZCode/DSH QA 目录，本次只改文档，不重新安装或修改配置。无对应新功能 issue。

## 2026-10-15 · #114 音频执行生命周期所有权

- AudioExecution 持有生成等待、暂停/首次开始门闩、播放器和完成 continuation；AVAudioPlayer delegate 事件替代执行轮询。取消代际隔离迟到生成和回调。
- PlaybackController 保留试听/回报队列区别、勿扰政策、Edge/system 备用与持久保存；保存失败不触发换声，完成保存重试不重播。系统语音 delegate 不改造。
- 恢复只消费实际暂停时设置的标记，门闩每次恢复重查，避免自然结束与异步回调之间重播。两轴审阅与验证边界见 QA。

## 2026-10-15 · PR #120 复审与合并授权

用户要求审阅、修好发现的问题、验证通过后合并，先不安装。两轴复审无新增真实路径缺陷，本次只补可控门闩取消回归和显式原生静音输出检查。默认测试仍无需音频设备；真实 AVAudioPlayer 完成回调与云端、人耳验收分别记录。通过后 squash 合并，不安装、不改生产配置数据。

## 2026-10-15 · Dock 图标满幅资源

用户纠正 B 图标未填满，改用无透明边、无预制圆角的满幅原稿并保留旧原稿供追溯。仅更新 Mac 图标，不改变菜单栏 C 或手机版 A。用户授权更新安装且要求 Dock 真实显示通过后才提交 PR；安装沿用现有二进制与签名，用户安装后截图完成视觉验收。无独立 issue，来源为用户直接反馈；不自合并。

## 2026-10-15 · PR #119 审阅与合并授权

用户明确要求审阅、有问题修复、验证通过后 squash 合并。规范与需求两轴无发现；同步主线时保留来源监控与图标两边追加记录。重新生成全部图标结果无差异、alpha 全不透明、安装资源一致且验签通过。无需重复安装或改业务配置；本轮授权取代本 PR 先前不合并的阶段性终点。

## 2026-10-15 · Antigravity 已知非完成终态

用户授权修复 unsupported 并验证真实接入、保留配置数据。以本机 agy protobuf 描述符确认终止原因 7–10，允许其作为无答复观察接入；不将它们当作完成信号，未知值继续拒绝。首次静默、实时轮询与去重不变，不迁移配置或删除空会话。已安装分支构建完成真实两轮验收；PR 交付，不自行合并。见 验收。

## 2026-10-15 · #115 音色目录所有权

- VoiceDirectory 拥有枚举、共享快照、失效及保存前校验；LineupCatalog 保留展示／搜索／分组，运行时语音和服务商网络仍归既有模块。不迁移存储。
- 有效快照跨页面重绘和再次打开保留；系统音色变化或 App 回到前台使其失效，下次消费者读取只枚举一次。保存系统选择不等待通知，先刷新后验证。
- AppModel 注入同一目录，包含来源分配及引导。Grok 动态项独立覆盖，避免系统刷新丢掉动态目录；音色身份、存量语言及运行时朗读目标解析保持原义。
- 独立分支及 PR 交付，不安装；交付时未收到合并指令，随后用户明确授权审阅 PR #121、确认无问题后 squash 合并，继续不安装。最终规范与需求复核均为 0 项发现。验证与未覆盖边界见 QA。

## 2026-10-15 · PR #122 复审合并授权

用户后续明确授权验证后 squash 合并，替代先前仅交付 PR 的终点。两轴无发现；同步 #121 只解决追加文档冲突，完整保留主线代码及两边记录。本轮重跑集成测试、隔离原生与真实只读来源扫描，不重新安装，不修改现有生产配置数据。

## 2026-10-15 · 更新后验收按安装产物定位

按用户要求补记图标和音频更新后的额度、真实播报与配置保留。版本号未变化时同时保留安装二进制哈希和 PID，不用最新 main 的合并状态推断受验版本。配置保留只覆盖本轮实际对比字段，播放过程产生的正常运行数据单列；恢复原暂停状态。正文 played 与人耳听感、当前刷新与历史手动 Key 验收分别记录。本次纯文档 PR，无新增功能 issue，不安装或修改现有配置。

## 2026-10-15 · 清理当前进度与重复文档

按用户要求关闭已由 #112 覆盖的 #110，不删除分支或改动其他工作目录。HANDOFF 以 #123 主线为基线，区分已合并、0.4.1 (5) 本机安装、v0.3.0 GitHub 发布与 #9 未完成验收；移除已过期的阶段指令和重复状态。旧票据索引只保留规格导航，UI 计划标为历史设计。docs/LESSONS.md 的独有条目并入根 LESSONS.md，已有两条不重复收录；安装教训按现行生命周期入口澄清为获授权安装时执行。QA、审阅、截图及结构化结果不改动；交接页独有的整链实测值继续保留。无新增功能 issue，本次只提文档 PR，不合并、安装或发布。

## 2026-10-15 · PR #124 审阅与合并授权

用户后续明确要求“审阅一下 #124，有问题就修复，确认没问题后 squash 合并，其他未提交改动继续别动”，取代本 PR 先前只交 PR 的终点。另要求在进度全部完成时归档无用对话并发布新版；本轮核对 #9 仍有未完成的真实来源、断网补收、辅助功能与人耳确认，条件尚未满足，不因文档清理提前归档或发布。审阅继续限于文档准确性、证据保留与范围，不启动 App 或修改其他工作目录。

#124 需求轴复审发现首版遗漏交接页独有的性能测量和额度提醒测试数，已将原文补回 HANDOFF 历史验收区；不改原 QA 文件。规范轴无发现。文档保留检查增加两组原记录逐字比对，旧结果仍不充当本轮执行证据。

## 2026-10-15 · Grok 全来源真实验收与运行配置修复

用户授权通过 computer use 配置 Grok 音色，明确清空指定 10 条待播、保留历史，查清 OpenCode 收件和重启配置问题并修复，其他未提交改动保持原样。平台默认全部使用 Grok，保留既有 Grok 独立覆盖、朗读语言和 Gemini 摘要服务；Grok Build 保持原停用状态。

OpenCode 界面启用与上游插件接线分别验收：本机缺少 Sonori V2 插件，调用现有安装器只指定 OpenCode，之后真实 CLI 新回报完成 Leo 正文播放。来源配置比较按声明为 Set 的四字段规范化，其他值逐项比较；不得用 JSON 数组顺序的哈希变化推断配置丢失。指定待播清空与历史删除严格分开，后续正常保留上限不冒充清空副作用。

八个已启用来源、跨机 Yobiru、日语摘要朗读、重播与暂停／恢复／跳过均保留本轮实际证据；另临时启用 Grok Build，原生默认会话新回报以 Rex 完成正文播放后恢复停用。自定义 UUIDv4 会话的时间缺失失败独立记录。用户听感、VoiceOver 全流程和真正断网等未完成项继续保留，不关闭 #9，不触发有条件的发布与对话归档。安装产物与后续代码修复分开记录，见QA。

## 2026-10-15 · 测试用途不得推断成功结果

本轮真实验收发现 Gemini 无依据的成功断言；按用户“有问题就修”的授权作最小修复。现有结构只能验证输出格式，无法逐项对齐事实；本补丁加强通用／日语保真提示和请求契约回归，更新生成缓存版本，不引入启发式输出拒收或额外模型调用。保留真实反例，明确离线回归不能替代修改提示后的线上质量复验；既有摘要和队列不迁移。独立 clone 基于本地 origin/main 提交，供 cherry-pick，不读真实凭据、不安装、不推送、不合并，不涉及另一 agent 的 Cursor 时间回退。来源为用户本轮直接请求，无新增功能 issue。证据见 QA。

## 2026-10-15 · Cursor 未知发生时间与接收时间分开

按用户本轮“有问题就修”的授权，修复验收中发现的旧会话新答复缺少 timestamp 时倒回创建日的问题；不为历史伪造精确发生时间。保留现有 Date 零值作为“来源时间未提供”的表示，新增可选 `sourceTimeUnknown` 标记，仅新解析的未知时间回报写 true；旧记录无此字段，不批量迁移或推测原时间。接收时间来自读取时的 now；仅用于最新回报的时间回退，不回写 occurredAt。

未知时间回报按接收时间执行原有 30 天/2000 条保留，不在重启时折叠为零；没有标记的旧零时间记录仍沿原清理规则。Cursor 的 byte/line 身份与正文哈希算法保持不变。仅对同身份、同正文及同状态的旧 Cursor 记录允许未知时间重读，保留旧记录原值与播放状态；已知时间或正文冲突仍拒绝。Cursor hook 从转录取得规范记录时同时传递未知标记，保持双入口去重。

保留既有标题排序、窗口布局和清理上限。子任务在独立 clone 提交后由主流程集成审阅，不读取真实 Cursor 数据。验收见 QA。

本轮继续验收发现同类 Grok Build UUIDv4 问题。随机 UUIDv4 fixture 确认：正常 assistant/string 正文解析成功，但 sessionStart 返回零，入箱时被保留规则立即淘汰。仅在 GrokBuildSource 复用同一未知标记，原 receivedAt 继续保存实际接收时间；补静默历史/实时入箱、重启去重、第二轮答复与过期清理回归。UUIDv7 的既有会话时间口径保持不变，不声称它是每条答复的精确发生时间。

## 2026-10-15 · 未知时间的轮询活跃窗口是必要衔接

`dccdef6` 初审指出：撤回 FileSourceMonitor 时间回退会使新未知时间回报失去原有六小时活跃窗口，文件静止十分钟后错误降频。这不是独立性能优化，必须与未知标记衔接。独立 follow-up 仅将 latestReportDate 的汇总输入改为 orderingDate；不改变六小时、十分钟和一分钟阈值，不改 LineupCatalog。通过真实 poll 入口验证每三秒检查、及时入箱/实时排队，以及窗口过后仍按分钟检查；不暴露私有状态为测试接口。主流程可先集成 `dccdef6` 再取本提交，仍不推送、安装或自行合并。

## 2026-10-15 · 全来源验收修复集成交付

上述子任务提交已集成到 `codex/grok-e2e-20261015`，按用户要求推送并提 PR；子任务阶段的不推送约束不作为集成交付终点。最终行为提交 `b325d52` 经完整测试、隔离原生检查和两轴审阅，证据绑定源码与产物哈希。新代码不安装、不自行合并；真实已安装版本的九来源 Grok 播放与修复后的离线验证分开记录。#9 尚有听感、断网、辅助功能及安装等未验项目，不满足有条件的发布与归档要求。

## 2026-10-15 · PR #125 审阅、合并与安装授权

用户明确要求审阅修复后 squash 合并，更新本机安装并补验修复后的真实收件与 Gemini 摘要，取代该 PR 先前只交付、不安装的终点。两轴复核无新增发现；26 项相关回归重新通过。安装沿用当前普通构建与固定 Apple Development 签名，不切换凭据来源；经统一安装入口备份旧包，保留收件箱与配置，其他工作区不动。安装及线上结果完成后单独追加，不提前计入。

## 2026-10-16 · #125 安装后的受控实收与摘要复验

按授权将 squash 主线 25e78d4 以原固定签名安装，版本号不变、产物以哈希绑定。未知时间的 Cursor / Grok Build UUIDv4 实时回报、OpenCode 插件收件和 Gemini 两个中文样本已在日常安装验证并完整 Grok 播放；真实重启保持。补收引起既有历史上限淘汰与配置／会话状态变化分别披露，不把整段 JSON 相等当作配置唯一证据。只补验本 PR 影响范围，不重复宣称九来源全量重跑或 #9 完成。安装后证据经独立文档分支与 PR 交付，保留早期 QA 原始边界。

## 2026-10-16 · #126 复审与合并授权

用户要求审阅确认后 squash 合并，再补 #9 可自动完成验收。规范轴发现 installation.json 文字引用误写 restart-result.json，已改为实际提交的 restart.json；需求轴无发现。仅修证据引用，不重跑构建或真实服务；后续 #9 新验收独立记录，其他工作区不动。

## 2026-10-16 · #9 自动验收与人工边界

按授权补可自动完成项，不再次安装相同代码。通过原生客户端／CLI产生固定测试正文，补日语摘要、Antigravity实播及三来源App离线补收；仅限制Sonori单进程出站网络，失败无备用，退出后正常启动、新回报播放恢复，不断开整机网络。失败样本保留，恢复以新回报证明，不冒充同一失败项重试。完整键盘历史路径、四秒胶囊关闭、跨Space及需要系统设置／人耳判断的项目仍列人工清单；#9只更新有证据的来源项，不整体关闭或发布。

## 2026-10-16 · 历史详情采用 A 阅读布局与 C 原文对照

用户明确选择上轮原型的 A，并要求加入 C 原文对照；实现验证后开 PR，先不合并、不安装。保留原生历史弹出层、列表筛选和已读／播放独立语义，新增只接收值与动作闭包的 ReportDetailView。有效摘要或译文优先展示，没有有效生成内容时直接展示原文；错误和实际换声提示始终可见。原文与处理记录默认折叠，选择另一条回报时重置详情展开状态。

对照状态仅在本次弹出层内存中存在；进入对照适度加宽（受屏幕宽度约束），详情空间不足时上下排列，退出恢复原宽度。若重新准备导致有效生成内容消失，也退出对照，避免宽弹出层失去返回入口；enqueue 本身不会清除摘要或译文。继续使用原有 markRead/enqueue/声音设置动作；不新增队列、状态机、存储字段或网络请求。

源码参考 open-claude-ui 的渐进展开和阅读层级，未复制其 React 代码或资产。三方案 HTML 继续留在上轮临时分支，不进入主线。加入仅受双隔离参数启用的合成历史样例及本进程弹出层截图，用于原生验收；不读取真实来源、凭据或安装实例。无对应独立 issue，来源是用户本轮明确请求。见 QA。

## 2026-10-16 · #144 合并授权与 #135 推进顺序

用户要求检查现有分支、合并可交付工作并整理到可继续开发的状态。PR #144（#130–#134）经代码阅读与本机构建、全量测试后由 Perplexity Computer 代为 squash 合并；未安装，真实界面与辅助功能观感仍待人工确认。`testReleaseDefaultCredentialsIgnoreEnvironmentWithoutDevelopmentBundle` 只在 login shell 导出 `SONORI_DEVELOPMENT_CREDENTIALS=1` 时失败，符合 AGENTS"非 login shell 执行"的约定，不视为回归。远端 11 个 `codex/*` 旧分支均已 squash 合并或被后续 PR 取代，无遗漏改动；是否改名为 `archive/…` 待用户决定，暂不处理。

#135 采用"两条线"推进：#136、#140、#141、#142 无前置可并行；存储主线 #136 → #137 → #138 → #139 串行；#143 作为收尾门禁。#139 改为修正现有 `cleanUpSessions` 的 30 天档案清理（含 `overridesDefaults` 缺省值被当作已改动的问题），不新增第二套规则。

## 2026-10-16 · #140 按活跃度分层轮询，休眠只交给来源发现接回

沿用轮询、不换 FSEvents。每个连接按最近活动分层：最近活动取观察到的指纹变化、建立基线时的文件修改时间与该身份最新回报的 orderingDate 三者最大值；首次基线读取本身不算活动（否则重启后全部连接都会假活跃十分钟）。2 分钟内活跃，每轮都查（直接调用 poll 也立即反应）；2–30 分钟温 15 秒；30 分钟–24 小时闲 60 秒；超过 24 小时休眠、不读指纹。取代 2026-10-15「未知时间的轮询活跃窗口」中的十分钟／六小时阈值，未知时间回报仍通过 orderingDate 计入活动；`activeSessionWindow` 六小时只保留给阵容显示。

休眠以「来源发现能看见」为前提：只有 Codex、Cursor、Grok Build、Grok Bot 且最近一次发现列出了同一路径的连接才会休眠，记录当时的发现修改时间；之后发现看到不同时间或不再列出该文件，即接回活跃层并唤醒循环。Antigravity（变化可能只在 WAL／transcript）、Yobiru（不参与发现）及发现未覆盖的手动接入保持闲层 60 秒，不休眠。接回保留基线与游标，因此只把新回报作为实时收件，已收历史由去重拦住；来源开关、自动接收、自动发现与 Grok 范围重置会让全部休眠连接先恢复轮询，待下次发现重新确认。

恢复静默改为跟随计划睡眠：一轮结束时记下到最早检查的间隔，下一次距上一轮超过「该间隔 + 15 秒」才视为离线恢复（原为固定 15 秒，配合 60 秒睡眠会把正常读取误判为恢复）。循环用 `Task.sleep(tolerance:)` 请求 90% 时长、10% 容差，唤醒落在到期前最后 10% 内，到期判断接受同一窗口；需要基线读取或发现接回时提前结束睡眠。会话清理与来源发现改由 `NSBackgroundActivityScheduler`（60 秒、容差 30 秒）触发，启动后首轮和设置变化要求的发现仍由循环立即执行。App 播放／额度／勿扰的 3 秒循环不在本单范围，未改，因此进程中断唤醒不预期改善。

## 2026-10-16 · #138 冷热分层：淘汰不删除，裁剪按冷区规则

按 #135「保留」「存储」小节实现，PR 只关闭 #138，不合并、不推 main。

- 热区是内存快照：最新 2000 条非置顶回报。置顶说话者（会话或平台置顶）的回报继续豁免；新增一条豁免：被待播任务引用的回报不按条数淘汰（从历史页重播冷区回报时它回到热区，播完后在下一次新增回报时照常淘汰）。日期无效或超过 30 天的回报仍然直接删除并取消待播，这与旧规则相同。
- 热区按条数淘汰的回报不删除，只把 SQLite 行标为 `hot = 0`；同一次更新里新增又被淘汰的回报（一次进来的量超过热区）按值交给写入器直接写成冷行，不会丢。启动只加载 `hot = 1` 的行。#137 的数据库在打开时加一列 `hot`，默认 1，无需迁移数据。JSON 回退没有冷区，淘汰即删除，与旧行为一致。
- 冷区规则：只裁 `hot = 0` 的行（热区行由内存管理）；接收时间早于 30 天前的裁掉，恰好 30 天的保留；总行数超过 200,000 或已用字节（页数减空闲页，裁剪后文件不缩小也不会重复计入）超过 512 MB 时，从最旧一侧继续裁到两项都满足；置顶说话者的行不裁。每行字节按元数据加正文估算，偏小时多裁，不会少裁。
- 冷区裁剪随每分钟的 `cleanUpHistory` 在写入器队列上执行，主线程不等；同步持久化模式（测试）才等待。每次实际裁掉行时把条数和裁剪后最早的非置顶回报日期写入 `meta.last_cold_trim`，状态面板显示最近一次的记录（重启后仍显示）；没有裁剪过则不显示该行。
- 历史页：每页 50 条，接收时间倒序、同一时间按 ID 升序（与旧热区排序的并列规则一致），游标为（接收时间, ID）。热区回报取内存最新状态，冷区回报从数据库读取，读取在写入器队列上执行、不先提交，主线程不等待；尚未提交的淘汰行在数据库里仍是 `hot = 1`，同样会被列出。筛选和搜索作用于整段历史后再分页，不再是「先取最新 50 条再筛选」。
- 冷区回报的已读在数据库原地更新；「全部标为已读」同时标记冷区。
- 不做：档案自动清理（#139）、轮询分层（#140）、健康采样口径调整、24 小时门禁。

## 2026-10-16 · #142 服务商会话池的区分与作废规则

语音和文本服务改为从共享 `ProviderSessionPool` 取 `URLSession`，不再每次请求新建、销毁。会话按服务的 scheme + host + port 区分，并绑定凭据指纹：只认 `Authorization`、`X-Api-Key`、`api-key`、`x-goog-api-key` 四个请求头，只保存 SHA-256 指纹、不保存原文。Edge 的 `X-MT-Signature` 这类按时间变化的签名头不参与区分，避免频繁换会话。同一服务换了凭据时，下一次请求新建会话，旧会话不再接新请求，改用 `finishTasksAndInvalidate()`：已在进行的请求照常完成，之后才作废（与删除语音凭据时的 `retireAll` 一致）。原因是 Edge 的 `Authorization` 是会轮换的 JWT，换 token 时若取消旧会话，会打断同一 host 上正在进行的合成（PR #146 图灵审查第 1 项）。

删除语音凭据（`VoiceServices.disconnect`）时移除全部语音会话条目，旧会话改用 `finishTasksAndInvalidate()`：正在进行的合成（包括其他服务商的）照常完成，之后会话才作废，下一次请求重新建连，代价只是一次握手。停用文本服务（`TextServiceCredentials.disable`）时作废全部文本会话，仍用 `invalidateAndCancel()`。整体移除的原因是会话按服务地址分组，没法从服务商可靠反查到地址。取消单条回报只取消当前任务，不作废会话。Qwen 每次合成仍新建 socket，只复用底层会话；Qwen 池与 HTTP 语音共用同一套无存储配置（`urlCache`、`httpCookieStorage`、`urlCredentialStorage` 置空，关闭 `httpShouldSetCookies`），只是超时用 Qwen 自己的 15 秒，避免长期复用的会话在多次握手之间保留 Cookie 或凭据（原先每次合成也是 15 秒上限）。HTTP 语音的超时、失败分类和测试替身 `sessionOverride`（每次新建、用完作废）不变。

PR #146 首轮本机验证在 Swift 6.4 / Xcode 27.1 下测试目标编译失败：`withValue` 闭包里的 `try` 全在 `#expect` 宏展开内，编译器推断不出闭包会 throw。修正为显式 `() async throws -> Void`，与 `ProviderWireTests` 的写法一致；同文件四处 `withValue` 闭包一并标注。本工单不做耗时对比（#143 门禁已以 not planned 关闭）。见 [PR #146](https://github.com/semantic-craft/sonori/pull/146)、[#142](https://github.com/semantic-craft/sonori/issues/142)。

## 2026-10-19 · 0.5.0 发版收口：build 7、main 冻结、#167 关闭

用户把推进决定交给代理。决定：#175–#180 并入 0.5.0，不另起 0.6.0（0.5.0 从未发布）；构建号升到 7，与本机已装、来源不明的 build 6 区分。发版前 main 只收发版阻塞修复，#168 VoiceOver 改到发版后作为 0.5.1。#167 关闭：#162 的凭据与键盘修复已由 #164、#165 合入，窗口与内存改动没有测得收益，来源读取改动没有出现过需要它的真实问题；分支 `codex/performance-closeout` 保留，出现问题时再按 PR #162 关闭说明单独拣选。验收由 Codex 用 computer use 按一份统一提示词完成，人耳听感由用户试听时确认。

## 2026-10-19 · #168 并入 0.5.0（build 8）

推翻上一条「#168 VoiceOver 改到发版后作为 0.5.1」。用户要求代码全部做完后只做一轮统一验收（Codex computer use）；0.5.0 还没验收，现在并入不会造成返工，改动约 40 行且有改前失败的回退测试。构建号升到 8，版本号保持 0.5.0，不另出 0.5.1。main 仍冻结，只收发版阻塞修复。见 [PR #182](https://github.com/semantic-craft/sonori/pull/182)。

## 2026-10-19 · 音色目录回到前台改为后台复查；状态面板关闭时放慢刷新

修改 #115 中「App 回到前台使快照失效」这一条：打开阵容或设置窗口会激活 App，原做法会在窗口第一帧的主线程上重新枚举系统声音并重建整个目录。改为回到前台时在后台枚举，只有已安装声音确实变了才替换快照并刷新页面；系统发出声音目录变化通知、保存前校验仍按原样同步失效、立即枚举。状态面板的刷新间隔改为可见时 3 秒、关闭时 15 秒；保活断言和状态变化提示音因此最多晚约 15 秒，持续不到 15 秒的短暂变化在面板关闭时可能不会被记录。来源：性能审阅第 4、5 项。

## 2026-10-19 · 实验：Edge 边合成边播（默认关闭）

性能审阅第 3 项：原来长回报要等全部分段合成、拼接后才出声。新增实验开关 `experimentalEdgeStreaming`（默认关闭，只作用于 Edge）：分段仍按 180 字切、两段并发，按顺序一段一段播放，第一段到了就开始。暂停在段与段之间同样生效；勿扰只拦第一段的开始。取舍：已经开始出声后，后面某一段合成失败就停止并标为失败，不换声、不用系统声音从头重读，以免同一条回报被重复播报；开始出声前失败，仍走原来的换声逻辑。段间可能有短暂停顿，需要人耳确认后再决定是否默认开启。

## 2026-10-19 · Edge 边合成边播保持默认关闭

用户规则：社区没有成熟方案就默认关闭。调查结论：社区有成熟做法，但和 #188 不是一回事。成熟做法是单次请求、服务商流式返回音频，用一个连续的解码或播放器边收边播，例如 edge-tts 的 `Communicate.stream()`（参考仓库 `edge-tts/src/edge_tts/communicate.py:566`）、claude-code-hooks-mastery 的 OpenAI `with_streaming_response` 加 `LocalAudioPlayer`（`.claude/hooks/utils/tts/openai_tts.py:68-75`）。在 Apple 平台上，通行做法是把各段转成同一格式的 PCM，在 `AVAudioEngine` 上用 `AVAudioPlayerNode.scheduleBuffer` 连续排队，实现无缝播放。#188 用的是多次独立请求，每段一个 `AVAudioPlayer`，段间会有停顿，不属于上述成熟做法，因此保持默认关闭。要默认开启，需要另开工单，改成 `AVAudioPlayerNode` 排队播放，并让人耳确认没有段间停顿。

## 2026-10-19 · 回报收件合成一个入口（`InboxStore.admit`）

文件接入（attach）、文件轮询（poll）、Hook 三条路径原先各自拼装「启用检查 → 建档 → 归项目 → 判定历史 → receive」，已经漂移。改为都调用 `InboxStore.admit(batch, origin:, now:)`：调用方只说明来源事实（`IntakeOrigin`：hook / attach(automatic:revived:) / poll(baselined:)），收件规则在一处；预期结果用 `IntakeOutcome`（received / duplicate / disabled）返回，只有证据冲突和存储错误才抛出。连接记录、基线、Cursor 转录核对、会话匹配和 ZCode 等待循环仍留在各自路径。

行为变化：自动收下的会话（含 Hook 建的）一律标为新会话并记接入时间，只有用户手动确认的不算；会话名统一为「显示名，否则旧名，否则平台名 · 会话尾号」。平台启用统一为 `SourcePreferences.isEnabled(platform:)`，`receive` 不再让已关闭的 Yobiru 或 Hook 平台自动排队；没有开关的平台视为开启。没有可用声音时不再拒绝接入（回报是证据，丢了比暂时播不了更糟），只在接入提示里说明。保留的差异：只有 Hook 路径建档后立即补齐平台说话者，文件平台仍在启动迁移时补齐，改成立即生效会改变阵容，另行处理。领域用语见 [GLOSSARY.md](../GLOSSARY.md)。

## 2026-10-19 · 平台元数据收进 Core 的一张注册表（`Platform`）

平台的名称、传输方式、是否需要用户打开、是否短会话、说话者归并方式原先散在三张名称表（`SourceKind.title`、`PlatformSpeakerNames`、App 的 `PlatformInfo`）、两份 `isShortLived` 和七八处硬编码平台列表里，加一个平台要改十处。改为 `SonoriCore/Platform.swift` 的 `Platform.all` 一处登记：`id`、`name`、`transport`（file / hook / yobiru）、`acceptsHooks`（Codex、Cursor 是文件平台但也收 Hook）、`requiresOptIn`、`isShortLived`、`speakerPolicy`（perAgent / platform / project），并由它提供 `isEnabled(in:)`、`setEnabled(_:in:)`、`awaitsOptIn(in:)`，`FileSourceMonitor` 不再按三种平台分支。`SourceKind` 只留作文件平台的持久化键；App 的 `PlatformInfo` 只剩图标和颜色，未知平台的「其他平台」占位也留在 App。

不改行为，不改 `SourcePreferences` 落盘格式（`disabledSources` / `enabledSources` / `hookDisabledSources` / `hookEnabledSources` / `yobiruEnabled` 原样读写）。「新平台默认关闭」的守门从 `SourceKind.legacy` 改为 `SourceOptInTests` 断言不需打开的平台恰为上线规则前的六个。`FileSourceMonitor.dormancyKinds` 仍是文件监视器自己的知识（Antigravity 跟随 WAL，不可休眠），只改为从 `SourceKind` 推出。

## 2026-10-19 · 「谁在说这条回报」收进说话者目录（`SpeakerDirectory`）

会话归并到哪个说话者原先拆在 `speaker(of:)`、`speakerMap()`、静态批量版 `speaker(of:projects:)`、`mergedSessions(of:)` 四处，App 的保留置顶和「最新回报」汇总又各自按 `speakerMap` 重算一遍。改为 `SonoriCore/SpeakerDirectory.swift`：由快照里的档案构造，提供 `speaker(of:)`、`members(of:)`、`rollUp(_:)`（说话者行显示其下所有会话最新的一条）和 `retentionPins(_:)`（项目说话者置顶时保留其会话历史）；`InboxStore.speakers` 每次快照变化后重建一次。

改名：`AgentIdentity.usesPlatformSpeaker` → `isMergedSession`（项目说话者下的会话也是 true，旧名误导）；`AgentIdentity.speaker` → `platformSpeakerID`（只给平台说话者，不看项目说话者）。`resolvedProfile` 两支相同的继承代码合为 `AgentProfile.speaking(like:)`，新会话与新项目说话者共用 `voiceChoices(like:among:)` 选同服务商、同语言、同模型的候选声音；两者的挑选规则（新会话按序轮换，项目说话者优先选平台内未用的）保持不变。不改行为、不改落盘格式。

## 2026-10-19 · 凭据：隔离判定只有一份，摘要取密钥收进凭据层

架构评审候选 4（凭据保险箱）先做低风险的一段：摘要凭据 `TextServiceCredentials.shared` 原先只把 `--ui-smoke-test`、`--installation-check` 当隔离运行，而语音凭据用 `VerificationRuntime.isIsolated`（另含三个音频冒烟、试听样本、真实链路验收）；这些运行里摘要会读真实钥匙串。改为 `TextServiceCredentials.live()` 也用 `isIsolated`。摘要每次尝试的「读密钥 + 配置未变检查 + Gemini 备用借用语音 Gemini 密钥」从 PlaybackController 移到 `summaryKey(for:voiceGeminiKey:)`。读等配置结束原先 50 ms 轮询，现与语音保存等待共用 `IdleWaiters`。

暂不合并两套栈为一个 `CredentialVault`：语音侧有 ACL 修复、读缓存与按服务商代数，文本侧有配置回滚，两边钥匙串条目名与格式不同；合并要改真实钥匙串路径，而代理不能用真实钥匙串验收（#156、#164 都在这里返过工）。等有真机验收窗口再做。

## 2026-10-19 · 视图按意图改设置；置顶保留规则归 Core

架构评审候选 6 的可确定部分。视图原先直接 `store.update` 改快照字段（新会话标记、平台默认、全局朗读、自动朗读、勿扰时段、千问区域），改为 `InboxStore+Settings.swift` 的具名方法（`acknowledgeNewSession`、`updatePlatformDefaults`、`updateDefaultReading`、`setAutomatic`、`setQuietHours`、`updateVoiceProviderSettings`）。App 原先装一个返回保留集合的闭包，里面写着「项目说话者置顶时保留其会话」；现在 App 只装 `isPinned`（读置顶偏好），保留集合由 Core 的 `SpeakerDirectory.retentionPins` 推出。

不做：把 `defaultVoice`、`preferredNewSourceVoice`、`availableVoices` 改成 `InboxStore` 构造参数。它们依赖 App 层的系统声音、已连接服务商和声音目录，store 在这些对象之前创建；改成构造注入要重排启动顺序并改动大量测试夹具，而目前没有观察到由安装顺序造成的错误。AppModel 对 FileSourceMonitor 的转发属性保留：删掉只是把调用点挪进视图。

## 2026-10-19 · 单次播报会话收进 `PlaybackSession`

架构评审候选 3 的最后一步（前两步为 #208 `SpeechPlan`、#209 试听 `Preview`）。`PlaybackController` 原先用十个互相牵连的变量记「正在放什么」：`current`、`preview`、`cloudActive`、`cloudGeneration`、`activeUtterance`、`remaining`、`preparation`、`announcedJobID`、`fallbackNote`、`phaseBeforePause`，开始、结束、跳过、换声各自清一遍，漏清一处就会让下一条卡住或重复播报。改为一个可选值 `PlaybackSession`：对象是回报或试听（`Subject`），进行到哪一段是 `Stage`（`preparing` 摘要／翻译、`cloud(generation)` 云端或提示音、`system(utterance, remaining)` 系统声音），外加已播报、换声说明、暂停前阶段三个随会话走的字段。`nil` 即空闲；结束统一走 `endSession()`。`current` 仍发布给界面，由会话派生。

没有照评审草案把 `synthesizing / backingOff / playing / paused / finished` 做成会话状态：这些是用户看到的阶段，已由 `PlaybackPhase` 发布，再存一份就是两处真相。暂停由收件箱的 `paused`（试听用 `Preview.paused`）决定，与正在跑哪一段正交；「已结束」就是会话为 `nil`。结果落盘失败时待重试的 `pendingFinish` 发生在会话结束之后，留在控制器。

不改行为与文案；唯一新增的是云端 `onStart` 先核对代数，而 `AudioExecution` 在回调前已检查取消，旧代数的回调本就到不了这里。因为是用户能听到的路径，HANDOFF「用户验收清单」加一项人耳回归。

## 2026-10-19 · 两套凭据栈共用一个钥匙串层 `CredentialVault`

推翻同日「暂不合并两套栈」的保留部分。合并的是钥匙串层，不是缓存与配置规则：`CredentialVault.swift` 收拢条目地址 `CredentialItem`（`.voice(provider)`、`.textService(id)`）、阻塞的 SecItem 读／写／重建／删除、拒绝类状态的归类，以及所有凭据写入共用的有序队列与修订号（原 `VoiceCredentialMutations`，改为按条目计）。语音的会话缓存与按服务商代数、摘要的配置回滚与等待仍留在 `VoiceServices`、`TextServiceCredentials`：它们是两种不同的使用规则，硬合会把一边的规则强加给另一边。

钥匙串条目的服务名、账户名、`Sonori` 标签（只给语音条目）与访问级别都和之前逐字相同，不迁移数据。唯一的行为变化：摘要凭据读取被钥匙串拒绝时，原先当作「没有密钥」，摘要报缺凭据，配置失败回滚时还会删掉这把看不见的密钥；现在报 `keychainDenied`，配置在任何写入前停下。摘要条目不加语音那样的 ACL 修复：重建条目要改真实钥匙串，等出现实际问题再做。

## 2026-10-19 · 选音色：先选语言，再选服务商，再选音色

用户在一次性 HTML 原型的三种方案里选了方案 C（原型已删除）。另两种是三级下拉、左栏服务商加右栏语言分段。阵容侧栏与「来源 › 平台默认」共用 `VoicePicker`：顶部是语言分段（中/英/日/韩），中间是服务商磁贴，显示该语言下的音色数和连接状态，没有音色的磁贴置灰但保留位置；下面是两列音色网格。未连接的服务也能浏览，点音色或「连接…」去连接。收藏变成一块磁贴，原来的「音色筛选」下拉和按语言·服务商分段的长列表取消。收藏操作移到右键菜单和辅助功能动作里，因为第二个行尾按钮会让两列放不下中文音色名。平台默认的「跟随全局」改成开关，关掉后要选了音色才保存。

## 2026-10-19 · 实时滚动：15 个会话 × 每个 2 条，阵容随之精简

用户的核心用途是办公时实时听最近在忙的几个项目的进度，不翻历史，"来一条走一条"。`InboxRetention.SessionLimits.live`（15 个会话，每个最新 2 条）由 App 在建 store 时设置：每个会话只留最新 2 条回报，更早会话的回报全部删除；这点数量远小于内存 2000 条上限，所以冷区（SQLite 中的历史）只剩置顶说话者的回报，旧版本留下的其他冷区行在下一次清理时删除。待播队列引用的回报（含正在播的）不删，裁剪不打断播报；置顶说话者不受影响、不占名额。

阵容随之精简：没有任何回报留下、加入已满 30 分钟、没有活跃连接、也没被自定义过的会话直接移出阵容（原为 30 天），项目说话者随最后一个会话一起移出；下次有回报会重新出现，用默认声音播。

规则挂在 store 的 `sessionLimits` 上而不是写死：大量既有测试验证的是 30 天冷热分区、分页与会话 7/30 天生命周期，这些机制在置顶说话者上仍然生效；`sessionLimits == nil` 保持原有行为。

## 2026-10-19 · 历史只留最近 15 个会话

用户的核心用途是办公时实时听最近在忙的几个项目的回报，不是翻历史；存一堆旧回报只增加内存和磁盘负担。`InboxRetention.sessionLimit = 15`：按会话（一次智能体对话，`Report.agent`）的最新回报排序，只保留最近 15 个未置顶会话的回报，更早会话的回报从内存和 SQLite 一起删掉，不再进冷区。原有的 2000 条内存上限、30 天和 200,000 条／512 MB 冷区上限保留，作为单个会话回报很多时的兜底。

按会话而不是按条数算：同一个会话的几条回报连起来听才有意义。待播队列引用的回报不删，裁剪不打断播报；置顶说话者照旧不受影响，也不占 15 个名额。会话档案（阵容）不随回报删除，仍按原有 7 天隐藏、30 天移出规则处理。

- 2026-10-20（#259，用户要求按体验走查修复）：人设独立于音色继承；系统声音支持人设语速／音高和摘要口吻，但不宣称换成配套声线。试听与正式播放共享效果解析，展示实际服务、声音和生效部分。音色配置维持平台／项目范围，不增加逐对话设置。首次引导允许接入安装后、第一条回报前保存平台默认声音，并显式选择每轮读原文、不自动错开；按平台或项目归属验证最终回报，单列播放状态。
- 2026-10-20（#261，用户确认的人设／播报内容／音色／演绎解耦方案）：四者各管一事。人设只管措辞（摘要口吻、开场）和默认声线；音色永远是用户选的，人设文件的 `voices:` 降为「推荐音色」，不再在中文朗读时替换请求里的 speaker；演绎是说话者自己的字段（预设：自然、沉稳成熟、活泼、轻声；或一句自定义指令原样发出），nil 跟随人设文件的声线与语速音高，设了就整体替换，不与人设声线混发。升级：之前「自选音色 + 人设（自选或跟随全局）+ 中文」的说话者实际听到的是人设配套音色，加载时一次性把它钉成所选音色（`personaVoicesPinned`），升级后听感不变；跟随平台音色的说话者不钉（钉就等于替它做了音色选择），改为按平台音色念——这是用户要的「不隐式换音色」。自定义演绎指令上限 50 字（千问 instruction 100 单位、汉字计二），云端供应商只收指令不收预设的语速音高。演绎暂不设全局默认，nil 即跟随人设。
- 2026-10-20（#262，解耦方案第二步）：播报内容的「形态」独立于人设：简短（≤150 字）、详细（≤500 字，展开原文的经过、依据、取舍，不补写）、行动优先（≤200 字，按 i-have-adhd 规则：第一句是用户下一步能做的事，再说刚完成什么，最后最多三件待决；失败只说原因和修法）、自定义（同简短 ≤150 字，偏好只进材料不进指令）。每种形态的上限写进提示词和输出校验，英文等按 4 倍字符数；旧配置里的 `decision` 作为「详细」解码。作用范围沿用设置 › 摘要的全局偏好，不加会话级设置；读原文不改写。
- 2026-10-20（#263，解耦方案第三步）：演绎转供应商指令沿用 #261 的通用路径，不为豆包另写分支；按模型再卡一道：豆包 `context_texts` 是 2.0 能力，手填旧资源 id 的音色不发指令并在侧栏说明原因，不静默换音色。对比试听做在侧栏演绎下方：同一句、同一音色、同一人设，只换演绎，走和正式播报同一个 `PersonaResolution`，不写入保存的选择。真实合成与人耳听感仍需真机真凭据，#264 的验收记录分开写。
- 2026-10-20（#264，解耦方案最后一步，界面按用户选定的「预设拆解」原型定版）：人设卡不再是「选人设」，而是一次性填表的快捷预设：每张人设卡填人设、人设文件推荐的音色（只在说话者的供应商有推荐、且朗读语言接受中文时）和「跟随人设」的演绎，不碰播报内容；「行动优先」卡只写全局播报内容。应用前展开确认块逐项列「X → Y」或「保持」，应用只写列出的字段。来源记在说话者上（`presetID`、`presetFields`、`presetEdits`）：人设卡和「行动优先」卡填不同的字段，先后应用互不清除，标题归人设卡，播报内容行标「来自行动优先」；`adjustVoice`／`assignVoice` 改到预设填过的字段就标「已单独改」，播报内容因是全局偏好改为按值推导（和预设写的不同即算改过，读原文时不标来源）；「恢复默认」连同预设一起清掉；没有 `presetID` 的旧配置一律显示「自定组合」，不按人设名猜。示例卡的文本是手写的人设×形态矩阵（五个内置人设 + 标准，各三种形态），不调模型，卡上写明；自定义形态按简短示意，读原文显示原文。没做：演绎的全局默认、按说话者的播报内容、用模型实时生成示例。

## 2026-10-20 · #273 平台声音只有一份配置

设置 › 平台与阵容 › 平台说话者共同读写 `PlatformDefaults.voice`，平台说话者不再持有可覆盖它的第二份音色；修改语速、音量、备用选项或应用含音色的快捷预设也经同一原子保存路径写入。人设与演绎继续独立。项目默认跟随平台，只有主动选择才自定；移除自动错开开关与分配逻辑，项目可只恢复音色跟随而保留人设与朗读设置。升级时设置页已有音色优先，未选择才接续旧平台说话者的自选；旧自动分配清除，项目手动选择保留。已入队的声音快照维持不变。

依据：用户指出两个平台入口一边千问、一边 MiniMax，并确认“平台声音只保留一份配置，两个入口保持同步；项目默认跟随平台，需要时再单独设置”。

## 2026-10-20 · Grok Build 恢复为原生 Hook 平台

用户要求恢复 Grok Build 并核对最新文档。采用 [官方 Hooks](https://docs.x.ai/build/features/hooks) 的 `~/.grok/hooks/sonori.json`，注册 `UserPromptSubmit` 与 `Stop`；不恢复已删除的会话文件轮询。按 [官方源码 event.rs](https://github.com/xai-org/grok-build/blob/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-grok-hooks/src/event.rs) 解析原生 camelCase 载荷，以 `promptId` 和回复内容的哈希生成回执身份，旧载荷无 promptId 时用事件时间；保持默认关闭，安装即启用，按平台 × 项目分配声音。Grok 会兼容加载 Claude 的 Hook，所以经 Claude 命令转发的原生 Grok 载荷也归回 Grok，不能绕过 Grok 开关或双播。失败、取消、子任务不当完成回报。`Stop` 是停止检查点，其他 Hook 可以要求继续，无法仅凭这一事件保证最终回复绝不再变；正文变化允许产生新回报。自定义 `GROK_HOME` 由 Sonori 进程环境或安装脚本 `--grok-home` 指定，隔离实例不继承真实目录。

## 2026-10-21 · Grok Bot 以缓存监视重新接入

用户要求把 Grok Bot（桌面聊天 App，`com.anysphere.sand`，不是 Grok Build）接回来，原话：「每个机器人都有自己的声音设置，实时播报，不存储任何记录」。这部分推翻 2026-10-20 去掉文件轮询的取舍，只对 Grok Bot：它的 Bot 跑在云端，本机没有 Hook 可装，客户端缓存是唯一能拿到回复的地方。

做法按现行架构，不复用旧 `BotCacheSource`：平台 id 改为 `grok-bot`（旧 `grok-bot-cache` 仍按已下线平台在加载时删除，声音设置不迁移），默认关闭；开启后 `GrokBotWatcher` 用 FSEvents 只监视 `sand-client-persistence` 一个目录，没有定时轮询；按文件名（base32 键）只读名册与私聊转录，其余缓存切片和登录信息不打开，单文件上限 8 MiB。名册上的私聊 Bot 才播，群聊与 Bot 间转发不播；用户消息作开场（`started`），Bot 的文本回复作完成。只播开启之后时间戳的新条目，各 Bot 已读到的 `seq` 只在内存，关掉再开或重启从那一刻起算，不回放旧对话。条目走与 Hook 相同的 `HookIngest.receive` 与内存收件箱；每个 Bot 复用项目说话者机制（`ReportBatch.speaker` = `bot:<id>`），因此各有声音、默认跟随平台，`state.json` 只多说话者，不存回复。

依据：用户本会话要求；Grok Bot 0.72.1 本机缓存结构（只看字段名，未读对话内容进仓库）。

## 2026-10-21 · #283 Herdr 只播状态

Herdr 是终端里跑多个编码智能体的工作区，本身只知道每个窗格里智能体的状态（`idle`／`working`／`blocked`／`done`），不带回复正文。用户选定第一版只播三种状态：开始、完成、等你确认；Claude Code、Codex、Antigravity、Grok Build、DeepSeek Harness 已有原生 Hook，Herdr 里跳过，避免同一轮播两次；说话者按「智能体 × 项目」分（`ReportBatch.speaker` = `<智能体>|<项目键>`）。

做法：平台 `herdr` 默认关闭，开启后 `HerdrWatcher` 连 `~/.config/herdr/herdr.sock`。Herdr 的状态订阅必须指定窗格，所以一条连接订阅窗格生命周期事件，每个要播的智能体窗格各一条 `pane.agent_status_changed` 订阅，生命周期事件触发一次 `agent.list` 对齐。只发 `events.subscribe` 与 `agent.list`，不装插件、不写配置、不发按键。Herdr 不在时用 FSEvents 等 socket 出现，不轮询。开启或重连只记录当前状态，不补播；`events_lost` 时重新对齐。完成与等你确认是固定短句，跟朗读语言走，作为准备好的文本直接朗读，不调摘要模型；`blocked → working` 视为同一轮不再开场，`done → idle`（用户看过）不重复。

没做：读窗格内容做摘要（终端画面噪音大，另作实验）、命名会话与远程机器。

依据：#283；Herdr 0.9.5 文档与源码（`src/api/subscriptions.rs` 状态订阅必须带 `pane_id`；`src/app/api_helpers.rs` 中 `done` 为未查看的 `idle`）；本机 Herdr 0.9.3 实测 `events.subscribe` 与 `agent.list` 的应答格式。

## 2026-10-21 · 平台详情直接设置说话者声音

设置 › 平台的详情页新增「说话者」段：列出该平台的平台说话者与项目说话者（Grok Bot 每个 Bot、Herdr 每个智能体 × 项目），每行显示「人设 · 音色」，点开是阵容侧栏同一个 `LineupVoiceDrawer`（以表单弹出），可选音色、人设、演绎和朗读方式。平台默认音色改为直接显示当前值与「选择默认音色」展开项，「改回跟随全局」为按钮，不再藏在开关后面。

依据：用户在平台详情找不到人设与风格设置。复用侧栏而不是另写一套控件，两个入口写的是同一份数据，不会出现 #273 那种两份所有权。

## 2026-10-21 · 说话者详情分成四段，组合行折叠

用户反映说话者详情（阵容侧栏与平台详情弹出的同一个 `LineupVoiceDrawer`）不知道该点哪里：九段平铺，预设卡没有单选标记，组合段标题直接写预设名，像重复。

做法：顶部分段控件分「声音／播报／对话／高级」，「对话」只在平台与项目说话者显示。预设卡加单选圈，已应用的标「当前」、点了未确认的标「待确认」，「应用」用主按钮并接回车。组合段标题改成「当前组合 · 来自 X」或「当前组合 · 自定」，恢复默认放到标题右侧。人设、播报内容、音色、演绎四行收起时只显示「标签 当前值 来源角标」，整行是按钮，一次只展开一行，默认展开音色。

依据：IBM Carbon 选择型卡片（单选卡用单选圈，整卡可点）；GitHub Primer 的保存方式（需确认的控件与即时生效的控件分区，确认用主按钮）、表单分组与渐进展开；Apple HIG 设置行「名称 · 当前值」。组合行不用 `DisclosureGroup`：音色行里还套着「选择音色」折叠组，两层系统折叠组在 AXPress 下互相干扰（按内层会把外层收起），`VoiceOverPathTests` 当场失败。

## 2026-10-21 · DSH 无插件只读监听（#290）

用户澄清：性能边界是 Sonori 不保存正文和会话副本，不是禁止读取 DSH 文件。Desktop 官方 API 存在，但当前 0.2.1-rc.2 外部访问返回 401，未找到官方配对入口。改为文件变化通知驱动的增量 V4 JSONL／Zstandard 帧读取：启动仅建立文件大小基线，变化时跳过历史压缩块，仅读新帧；新回合的开始与 completed 最终正文进入既有有界内存收件箱。游标、去重水位和最多 32 个活动回合均只在内存；重启重新基线，不补历史。继承的 fork 前缀、子任务、取消和中断不播，半帧等完整后再处理。

解压使用已安装 DSH Desktop 随附 Node 的内置 zstd；一个受 Sonori 父进程管道约束的子进程，不加载 DSH profile、模型凭据或插件，无新增依赖。旧插件 HTTP 返回 410，产品只保留单一路径。固定上限为 8192 个会话文件、单帧解压 16 MiB、最终正文 256 KiB；超出或未知格式不播；V4 读取／解压失败显示状态，其他版本文件跳过。缺少 Desktop 或会话目录时提示重新启用。当前只观察默认 `~/.dsh/sessions`，不自动枚举其他根目录。
