# Sonori 现行决策

只记录当前实现仍需遵守的取舍。阶段验收和已完成工作的证据见 [PR](https://github.com/semantic-craft/sonori/pulls?q=is%3Apr+is%3Amerged)，历史版本说明见 [Releases](https://github.com/semantic-craft/sonori/releases)；当前状态与人工验收只在 [HANDOFF](HANDOFF.md) 维护。被新方案替代的决定从本页移除。

## 正文只在内存

用户要求办公时实时听进展，不保存回报历史。`InboxPersistence.stored` 在保存前清空 reports 和 queue；`state.json` 只保存说话者与设置。收件箱按会话保留最新 2 条、最多 15 个会话，待播与置顶不裁；重启清空回报、队列和去重游标。当前版本不再导入旧 SQLite；只加载 Rust 设置格式。读取来源文件与保存正文是两件事：允许必要的只读增量读取，不复制会话。

系统日志（子系统 `Sonori`）同样不记正文：只记原因代码、平台、服务商和报告键（来源、会话与原生 ID 的 SHA-256 前 4 字节），不记提示词、字段值或原始 ID。类别 `Hook` 记每个钩子的结果（`received`、`duplicate`、`disabled`、`ignored`、`lifecycle`、`conflict`、`missingCompletion`、`retired`）和监听端拒收的 HTTP 状态码；类别 `Playback` 记每条回报的终态、失败原因代码和提示句结果（`notice=spoken|failed|skipped|cancelled`）。

语言检查共用 `TextLanguageCheck`：先识别全文；日语目标未通过且含平假名时，仅在识别副本去掉大写开头的拉丁专名／缩写和数字开头的版本号，再无约束识别，朗读正文不变。保留普通小写英文和汉字；无假名的短文本仍可能因无法确定语言而被拒。不得用强制日语语言提示放行（会把明确中文也判成日语）。`TextLanguage` 日志只在全文未通过时记录目标、全文识别、复判语言代码和接受结果，不记录正文；这些代码是识别器判断，不等于真实模型语言的人工确认。

日语摘要若只有语言或长度不合规，先按纯文本译文边界核对响应结构，再用同一摘要服务对已生成摘要作一次日语修正；不重发任务上下文或人设，不换 TTS、不放宽语言检查。修正要求保留结论、风险、未验证范围与判断事项，并留出字数余量；仍按原摘要长度、格式与语言检查，第二次失败就拒播。工具调用、拒绝、截断与异常格式不进入修正。只有这类错误增加至多一次请求，结果仍只在内存。

## 单一所有权

- `Platform` 登记平台身份、接入与启用策略；`SourcePreferences` 拥有启用状态。新增来源默认关闭，关闭后不接收、不入队，阵容隐藏对应说话者。
- `InboxStore.admit` 统一建档、说话者归并、去重和入队；来源适配器只提供事实与完成语义。`SpeakerDirectory` 统一“谁在说”，昵称不是身份。
- `PlaybackSession` 拥有单次播报／试听的执行状态，结束统一清理；可见播放阶段由 `PlaybackPhase` 表达。`AudioExecution` 拦住已取消或过时代数的回调。
- `VoiceServices` 拥有音色目录和服务会话缓存。回到前台时后台复查声音，声音变化才更新目录，避免窗口第一帧卡顿。
- 界面通过明确意图修改 Core 设置，置顶与保留规则归 Core；平台默认声音只存一份，项目可以覆盖。

## 凭据与安装

语音与摘要共用 `CredentialVault` 的钥匙串地址、阻塞操作和写入队列；两者各自的缓存、修订代数、回滚策略仍归服务层。钥匙串读取离开主线程，拒绝与超时明确显示，不能将拒绝当成“缺失”后删除凭据。语音旧条目的 ACL 修复仍限定在语音路径，摘要不额外重建条目。

日常安装必须沿用固定证书签名；`stable-sign-identity.sh` 找不到身份即失败，`app-lifecycle.py install` 拒绝 ad hoc 和更换已有身份。公开发行单独用 Developer ID、hardened runtime、公证与 stapling；日常安装为保留钥匙串信任继续使用 Apple Development，两者分开报告。生产版不编入开发凭据入口。

## 隔离验收与临时产物

统一通过 `app-lifecycle.py` 启动隔离实例：临时数据、独立偏好、内存凭据、固定 QA 标识、独占锁、随父进程退出及到期清理。首次引导只观察 fixture。旧包比源码早时拒绝运行，避免构建失败后误验旧包。显式指定的数据目录与原生报告保留给当次验收，交付后回收；只注销核实过的构建入口，不动日常 App。

测试不能通过“正在测试”推断供应商成功；fixture、真实服务、原生播放、人耳确认分别记录。历史证据不能充当新包验证。

## 播报与音色

所有智能体平台对齐 Antigravity 原生通知模型（`Show system notifications / Play a sound when your action is needed or the agent finishes`）：**全面取消回合开始与新会话自我介绍播报**，仅在会话／回合完成或需要用户确认时播报。Hook 安装器只注册 `Stop` 事件并自动清理历史遗留的 `UserPromptSubmit` 与 `PreInvocation`；所有解码器（Codex、Antigravity、DeepSeek Harness、Cindy、Grok Bot、Herdr）不再产出 `is_opening` 开场事件。

选音色沿语言 → 服务商 → 音色，已连接的服务商紧随系统声音排在未连接服务商之前，搜索框支持跨全部服务商匹配服务商名与音色；未连接的服务可浏览并原位弹窗连接。人设、声音、演绎与正文形态独立；平台详情和阵容共用编辑器。完成回报采用**平时 0 开销、结束瞬间全对话零留存 O(1) 流式脉络提取与四要素整点新闻简讯**：不在后台常驻轮询会话目录，也不在内存或磁盘保留完整对话；仅在 `Stop` 钩子到达瞬间（或 DSH 新帧到达时）用有界单行读取器（`read_bounded_jsonl_line`，单行缓冲上限 256 KiB，多 MB 工具输出行原地排水至 `\n` 不扩堆）从字节 0 流式扫描完整会话（Codex `rollout-*.jsonl`、DSH `~/.dsh/sessions/**/*.v4.jsonl.zstd`、Antigravity `transcript.jsonl`），只把第 1 轮立项初衷、至多 3 条前序阶段脉络、本轮指令、关键动作、待确认问题与最终回复聚合成 `< 4 KiB` 的 `ConversationArc`，扫描结束立即释放缓冲。摘要默认采用 OpenAI `gpt-5.6-luna`（支持 `SONORI_OPENAI_SUMMARY_MODEL` 覆盖；推理模型省略 `temperature`，固定 `reasoning_effort: "low"` 与 `max_completion_tokens: 1024`，持久化 `summary_provider`／`summary_form` 并在首选未配密钥时回退已连接服务商），融合新闻联播快讯立意与 BBC／NPR 整点简讯叙事，在 2 至 3 句自然口语内串联**正在做什么事、追求的目标或目的、整体进展如何、刚刚完成了哪一步（或待确认事项）**；严禁念出原始目录名、仓库英文名、文件名、代码标识符、平台或智能体称谓（Antigravity、反重力、Codex、Claude、Gemini、Agent、智能体、助手）及「快讯：」「某某快讯」等机械前缀，起句随语境自然变化。日语短讯保持上限 160 字、2 句与一次纯文本重写不变；正文形态与语言遵循用户选择，失败不擅自换声，显式允许备用时才使用同语言备用。

不能播的完成回报不静默：要求的摘要或翻译失败、正文与朗读语言不符、朗读语言与音色对不上或内容超长时，用该说话者绑定的音色念一句它的语言（中、日、英、韩；其他语言不念）的「〈说话者〉的回报没有播出」和原因类别（摘要或翻译／语言与音色／太长），然后照常标失败并保留原因。这句只试一次，不换声、不重试、不弹胶囊，回报不记为已开始，跳过它仍算失败；勿扰时段里和普通回报一样等到结束再念，开场和音色本身不可用时不念。朗读原文语言时摘要失败照旧回退念原文。新平台的默认朗读语言不被建议音色接受时改为「跟随音色」；平台默认页与声音侧栏在两者不兼容时显示常驻提示。

DeepSeek 在现有语音播报、试听、语音摘要与静音简报撰稿中共用服务商凭据。文本请求使用 `deepseek-flash`，显式关闭默认思考模式以适应即时简报；不默认替换用户选择的摘要引擎。TTS 使用 `POST /v1/tools/tts`、`format: pcm`，解码 24 kHz／16 位／单声道 PCM 后封装 WAV，音色仅列官方 `stella`（海星）与 `tide`（暗潮）。按现有 180 字分块上限完整合成，HTTP 中断、服务错误与不完整 PCM 均报失败，不暗中降级系统声音；语速、音高和演绎不传给服务端，界面说明并禁用语速滑块。搜索、网页抓取、OCR 和 ASR 没有当前产品消费者，不为本次接入新增后台调用或界面。依据：[语音合成](https://api-docs.deepseek.com/zh-cn/guides/tts/)、[模型](https://api-docs.deepseek.com/zh-cn/quick_start/pricing/)、[思考模式](https://api-docs.deepseek.com/zh-cn/guides/thinking_mode/)。

Edge 分块边合成边播实验保持默认关闭：目前每段独立播放器存在段间停顿。默认开启前需要连续 PCM 播放队列和真实听感验证（#188）。

## 2026-10-20 · #273 平台声音只有一份配置

设置 › 平台与阵容 › 平台说话者共同读写 `PlatformDefaults.voice`，平台说话者不再持有可覆盖它的第二份音色；修改语速、音量、备用选项或应用含音色的快捷预设也经同一原子保存路径写入。人设与演绎继续独立。项目默认跟随平台，只有主动选择才自定；移除自动错开开关与分配逻辑，项目可只恢复音色跟随而保留人设与朗读设置。升级时设置页已有音色优先，未选择才接续旧平台说话者的自选；旧自动分配清除，项目手动选择保留。已入队的声音快照维持不变。

依据：用户指出两个平台入口一边千问、一边 MiniMax，并确认“平台声音只保留一份配置，两个入口保持同步；项目默认跟随平台，需要时再单独设置”。

## 2026-10-21 · Grok Bot 以缓存监视重新接入

用户要求把 Grok Bot（桌面聊天 App，`com.anysphere.sand`）接回来，原话：「每个机器人都有自己的声音设置，实时播报，不存储任何记录」。这部分推翻 2026-10-20 去掉文件轮询的取舍，只对 Grok Bot：它的 Bot 跑在云端，本机没有 Hook 可装，客户端缓存是唯一能拿到回复的地方。

做法按现行架构，不复用旧 `BotCacheSource`：平台 id 改为 `grok-bot`（旧 `grok-bot-cache` 仍按已下线平台在加载时删除，声音设置不迁移），默认关闭；开启后 `GrokBotWatcher` 用 FSEvents 只监视 `sand-client-persistence` 一个目录，没有定时轮询；按文件名（base32 键）只读名册与私聊转录，其余缓存切片和登录信息不打开，单文件上限 8 MiB。名册上的私聊 Bot 才播，群聊与 Bot 间转发不播；用户消息作开场（`started`），Bot 的文本回复作完成。只播开启之后时间戳的新条目，各 Bot 已读到的 `seq` 只在内存，关掉再开或重启从那一刻起算，不回放旧对话。条目走与 Hook 相同的 `HookIngest.receive` 与内存收件箱；每个 Bot 复用项目说话者机制（`ReportBatch.speaker` = `bot:<id>`），因此各有声音、默认跟随平台，`state.json` 只多说话者，不存回复。

依据：用户本会话要求；Grok Bot 0.72.1 本机缓存结构（只看字段名，未读对话内容进仓库）。

## 2026-10-21 · #283 Herdr 只播状态

Herdr 是终端里跑多个编码智能体的工作区，本身只知道每个窗格里智能体的状态（`idle`／`working`／`blocked`／`done`），不带回复正文。用户选定第一版只播三种状态：开始、完成、等你确认；Codex、Antigravity、DeepSeek Harness 已有原生接入，Herdr 里跳过，避免同一轮播两次；说话者按「智能体 × 项目」分（`ReportBatch.speaker` = `<智能体>|<项目键>`）。

做法：平台 `herdr` 默认关闭，开启后 `HerdrWatcher` 连 `~/.config/herdr/herdr.sock`。Herdr 的状态订阅必须指定窗格，所以一条连接订阅窗格生命周期事件，每个要播的智能体窗格各一条 `pane.agent_status_changed` 订阅，生命周期事件触发一次 `agent.list` 对齐。只发 `events.subscribe` 与 `agent.list`，不装插件、不写配置、不发按键。Herdr 不在时用 FSEvents 等 socket 出现，不轮询。开启或重连只记录当前状态，不补播；`events_lost` 时重新对齐。完成与等你确认是固定短句，跟朗读语言走，作为准备好的文本直接朗读，不调摘要模型；`blocked → working` 视为同一轮不再开场，`done → idle`（用户看过）不重复。

没做：读窗格内容做摘要（终端画面噪音大，另作实验）、命名会话与远程机器。

依据：#283；Herdr 0.9.5 文档与源码（`src/api/subscriptions.rs` 状态订阅必须带 `pane_id`；`src/app/api_helpers.rs` 中 `done` 为未查看的 `idle`）；本机 Herdr 0.9.3 实测 `events.subscribe` 与 `agent.list` 的应答格式。

## 2026-10-21 · 平台详情直接设置说话者声音

设置 › 平台的详情页在「接收」正下方置顶「默认音色与朗读」，默认展开「选择默认音色」并带跨服务商搜索与试听，「恢复默认」为按钮，不再藏在页面底部或开关后面。下方「说话者」段列出该平台的平台说话者与项目说话者（Grok Bot 每个 Bot、Herdr 每个智能体 × 项目），每行显示「人设 · 音色」，点开是阵容侧栏同一个 `LineupVoiceDrawer`（以表单弹出），可选音色、人设、演绎和朗读方式。

依据：用户在平台详情找不到人设与服务商音色设置（#371）。复用侧栏而不是另写一套控件，两个入口写的是同一份数据，不会出现 #273 那种两份所有权。

## 2026-10-21 · 说话者详情分成四段，组合行折叠

用户反映说话者详情（阵容侧栏与平台详情弹出的同一个 `LineupVoiceDrawer`）不知道该点哪里，且二次确认多余（#371）。

做法：顶部分段控件分「声音／播报／对话／高级」，「对话」只在平台与项目说话者显示。「当前组合」置顶，恢复默认放到标题右侧；音色、人设、播报内容、演绎四行收起时只显示「标签 当前值 来源角标」，整行是按钮，一次只展开一行，默认展开第一行「音色」及其内部的「选择音色」。下方「快捷预设（可选）」卡片点击即刻生效，不再弹二次确认条；语速与音量滑块直接显示等宽数值与单位（`1.0×`、`100%`）。

依据：优先直达音色配置并消除可逆操作的二次确认（#371）；Apple HIG 设置行「名称 · 当前值」。组合行不用 `DisclosureGroup`：音色行里还套着「选择音色」折叠组，两层系统折叠组在 AXPress 下互相干扰（按内层会把外层收起），`VoiceOverPathTests` 当场失败。

## 2026-10-21 · DSH 无插件只读监听（#290）

用户澄清：性能边界是 Sonori 不保存正文和会话副本，不是禁止读取 DSH 文件。Desktop 官方 API 存在，但当前 0.2.1-rc.2 外部访问返回 401，未找到官方配对入口。改为文件变化通知驱动的增量 V4 JSONL／Zstandard 帧读取：启动仅建立文件大小基线，变化时跳过历史压缩块，仅读新帧；新回合的开始与 completed 最终正文进入既有有界内存收件箱。游标、去重水位和最多 32 个活动回合均只在内存；重启重新基线，不补历史。继承的 fork 前缀、子任务、取消和中断不播，半帧等完整后再处理。

解压使用已安装 DSH Desktop 随附 Node 的内置 zstd；一个受 Sonori 父进程管道约束的子进程，不加载 DSH profile、模型凭据或插件，无新增依赖。旧插件 HTTP 返回 410，产品只保留单一路径。固定上限为 8192 个会话文件、单帧解压 16 MiB、最终正文 256 KiB；超出或未知格式不播；V4 读取／解压失败显示状态，其他版本文件跳过。缺少 Desktop 或会话目录时提示重新启用。当前只观察默认 `~/.dsh/sessions`，不自动枚举其他根目录。

## 2026-10-22 · 状态、动作与反馈同源

走查 #303、#305–#322、#325、#328 后定下的界面约束，适用于菜单栏面板、设置各页、阵容与声音侧栏：

- 可见状态文字、按钮动作和 AX 值从同一个模型值推出（`PanelStatus`、`PlatformLink.label`、`ConnectionStatus`、`SpeakerStanding`）；视图不私藏状态副本，不解析文案。
- 一行一个主动作，由状态决定；偶发动作收进菜单，移除 Hook 这类破坏性动作用原生 alert 二步确认，取消为默认键。
- 每个动作有自己的结果：成功与失败分开显示，失败写原因并给可做的下一步（如「重试」）；跨页结果走 `model.notice` 底部「操作结果」浮层，数秒后自清；禁用控件旁写明原因。
- 定时静音与手动／时段勿扰是三态，互不改写；Hook 安装状态是 published 集合，安装或移除后各入口同帧更新。
- `.accessibilityIdentifier` 只放在无障碍元素上（`Form`、按钮，或 `.accessibilityElement(children: .contain)` 的行），不放在 `Group` 或普通 `HStack` 上，否则会盖掉子元素的标识。

依据：用户 2026-10-22 指出已接入的 Mac 仍被要求「设置平台」及多处粗糙交互；做法参考 AgentDock 的固定状态词表、单动作行与逐动作反馈，只借机制，未复制代码。

## 2026-10-22 · Antigravity 桌面 App 2.x 的回合边界

用户要求支持最新的 Antigravity 桌面 App（`com.google.antigravity`，不是 IDE）。App、IDE 与 `agy` 共用一个 harness 和 `~/.gemini/config/hooks.json`，使用名为 `sonori` 的 `Stop`，不另装一套；App 自 2.6.0 起才在回合结束时运行自定义 Hook。命令 Hook 的载荷不带正文（`lastUserInput`、`finalModelOutput` 是内部字段，交给命令前被剥掉），仍按钩子给的路径读本轮 transcript：

- `transcriptPath` 收本会话 `brain/<会话>/.system_generated/logs/` 下的 `transcript.jsonl` 或 `transcript_full.jsonl`：App 2.25.0 实际给完整版（`BuildHookArgsCommon` 调 `GetFullTranscriptPath`），官方文档示例写的是精简版。给哪个都读同目录的精简版。
- 先从字节 0 流式扫描精简的 `transcript.jsonl`（单行上限 256 KiB，超长工具输出行原地排水不扩堆），载荷缺顶层 `cwd` 时从 `<user_information>` 提取工作区路径归入项目说话者与 `SessionLocator`；仅当最终回复那几步被截断（`truncated_fields` 含 `content`）时，才按匹配的 `step_index` 流式扫描 `transcript_full.jsonl` 补全正文并立即释放缓冲，取不到用精简版。
- 回复是运行结束时模型最后的文字：最后一次工具调用之后的 `PLANNER_RESPONSE`。带工具调用的那句是过程叙述，不当回复。
- `terminationReason` 为取消、停下（HALT）、出错或达到上限（`MAX_*`），或 `error` 非空时，不当完成回报；不认识的原因照常回报。`fullyIdle` 不过滤：后台进程可能一直不结束，同一回复的第二次 `Stop` 由去重吞掉。
- 子代理与需确认状态（REA 逆向 `/Applications/Antigravity.app` `app.asar` 与 `bin/language_server` 内嵌 Hub UI `extracted_hub_ui/main.js`）：Antigravity 的两项通知与提示音开关（`enableNotificationsForSpecialEvents`、`enableSoundsForSpecialEvents`）在 `oJa()` 中间件里通过 `kJa`（遍历 `summary.waitingSteps` 匹配 `runCommand`、`openBrowserUrl`、`askQuestion`、`requestedInteraction.permission` 并播放 `/antigravityActionRequired.mp3`）与 `lJa`（`notFullyIdle` 归零、过滤 `trajectoryMetadata.parentConversationId` 子代理与 `USER_CANCELED` 后播放 `/antigravityCascadeDone.mp3`）触发。Sonori 的 `AntigravityDecoder` 对齐这两条边界：过滤含 `parentConversationId` 的子代理载荷，并在 `Stop`／`ActionRequired` 时提取 `waitingSteps` 或末尾 `ask_question` 工具调用作为需确认播报；由 `scripts/verify-antigravity.py` 默认加载 `.envrc` 的 `OPENAI_API_KEY`（`gpt-5.6-luna` 整点简讯 + `gpt-4o-mini-tts` `openai:marin`）全自动验证。
- 回合身份含提示词的 `step_index`：同一会话再输入同样的话（如「继续」）仍识别为新一轮完成回报，并经全对话脉络衔接第 1 轮立项初衷与前序进展。
- 载荷对不上时（缺字段，或 `transcriptPath` 不是本会话在 `~/.gemini/antigravity*/brain/` 下的这两个日志之一），状态栏写明哪一项不符；系统日志（子系统 `Sonori`、类别 `Hook`）记事件、原因代码和载荷顶层字段名，不记字段值。收下却没有回报的事件（运行没以回复结束、精简版里没有本轮、没有回复）也在这里记原因代码。真实载荷只在用户的 Mac 上出现，代理不读，这是对不上时唯一能看到的线索。

依据：App 2.25.0 随附的会话记录说明（字段含义，以及「先读精简版、有截断才回查完整版对应行」）；App 内置 language server 的终止原因枚举（`EXECUTOR_TERMINATION_REASON_*`）；[官方 Hooks 文档](https://antigravity.google/docs/hooks)与 2.6.0 更新说明；2.25.0 language server 函数表中 `hooks.BuildHookArgsCommon` 对 `artifacts.GetFullTranscriptPath` 的调用，以及一轮真实对话的拒收日志（`transcriptNotLog` 与载荷字段名，[#341](https://github.com/semantic-craft/sonori/issues/341)）。只看了字段名、枚举与函数表，没有读真实 `~/.gemini` 的内容。


## Cindy 最终回复接入

Cindy 来源采用出口 hook、随包 Node worker 和现有 `/hook` 接收链路，默认关闭，统一使用 Cindy 平台说话者。适配器只提供身份、投递 ID、正文与时间，入箱、去重、摘要和声音沿用现有所有者。不读取数据库来补工作目录，不另建正文存储或播放器。

每条回报只尝试发送一次；失败仍向 Cindy 返回 allow，不重写原回复、不补送历史。Node worker 按需运行，通信只到本机 Sonori，RPC 参数不能改变端口或令牌路径。测试通过依赖注入使用临时令牌和隔离端口，不读取真实配置。

Cindy 的 hook ID 是投递 ID，不是持久回合 ID。只保证相同投递身份在当前收件状态下去重；宿主重发、账号切换与底层引擎的跨来源重叠需要真实宿主证据，不能用正文相等猜测身份。接收成功、合成播放和人耳听感分别报告。

## 2026-11-11 · 静音新闻简报模式与单会话便签跳回

新增静音文本播报模式（`BroadcastMode::SilentBulletin` 及组合模式 `VoiceAndBulletin`），解决不便出声场景下瞬时胶囊易错过且无法定位原对话的问题：

1. **撰稿与合成正交解耦**：新闻撰稿独立为 `sonori-editorial-worker`（`BulletinPipeline`），采用固定三栏纯文本电报版式（标题／导语／要点）加用户自定义文风提示词，带无密钥确定性提炼兜底；`SilentBulletin` 完全旁路 TTS 与音频队列（零语音请求、零配额消耗），并在菜单栏铃铛（`SuzuBellState::SilentBulletin`）与面板显式标示。
2. **按会话归并、点按跳回不消失**：`EphemeralInbox.bulletin_board` 以 `ConversationKey`（平台 + 会话 ID）而非项目说话者去重，同仓库并发会话各自成笺，同会话新回合原地替换；同屏上限 3 或 4 张，满额来新未读时优先把已跳转便签退入 `+N 待阅` 折叠栏。点击便签触发 `MacosSessionFocusBackend`（Herdr 窗格聚焦、tmux 窗格、Codex 桌面深链、IDE 工作区路径唤醒、终端 TTY 定位）并将便签标为 `Visited` 留存不消失；`SessionLocator` 与简报正文仅驻留内存，绝不写入 `state.json` 或跨 C ABI 泄漏本地路径。
3. **双锚点不抢焦点面板**：`BulletinPanel` 保持 `.nonactivatingPanel` 与 `canBecomeKey == false`，配合 `FirstMouseHostingView` 首击直达与 `constrainFrameRect` 刘海贴合，支持「灵动岛微章」与可拖拽「屏幕角落便签栈」切换。

## 2026-11-09 · 对齐 MSIME 的纯 Rust 内核 + C ABI + 原生 AppKit/SwiftUI 宿主架构

放弃并彻底删除 22,387 行 `gpui-kit` 实验视图层（`crates/sonori-ui`）及全部 GPUI 依赖，不保留兼容代码。架构对齐 [`metasequoiaime/msime`](https://github.com/metasequoiaime/msime) 及舰队同源仓库（`kotone`、`koe`）的三层边界（见 [ARCHITECTURE.md](ARCHITECTURE.md)）：

1. **纯 Rust 业务与音频内核（`crates/`）**：`sonori-contract`、`sonori-domain`、`sonori-ingest`、`sonori-audio`、`sonori-macos-sys`、`sonori-app` 承担 100% 平台摄取、说话者归并、音色继承、摘要重写、钥匙串串行队列与连续 PCM 播放；所有 `.rs` 单文件硬上限 `<= 800` 行，零 UI 框架依赖。
2. **版本化 C ABI 宿主桥（`crates/sonori-host-api/`）**：导出 `include/sonori_client.h` 与 `libsonori_host_api.a`，宿主与内核只经带单调代次（`revision`）的只读投影快照与 `UserIntent` 交互。
3. **macOS 原生双轨宿主（`platforms/macos/`）**：**AppKit** 负责常驻菜单栏 `NSStatusItem`（五态矢量铃铛 `SuzuGlyph`）、不抢焦点的顶部胶囊 `CapsulePanel`（`NSPanel` `.nonactivatingPanel`）、300pt 菜单栏弹出面板及 Dock 显隐策略（`NSApp.setActivationPolicy`）；**SwiftUI**（通过 `NSHostingController` 嵌入）负责阵容墙 `LineupWall`、四段折叠声音抽屉 `LineupVoiceDrawer`、设置窗 `ShellSettingsView` 与首次引导 `OnboardingView`。Swift 侧不重复实现任何业务或网络逻辑。
