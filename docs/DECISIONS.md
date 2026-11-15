# Sonori 现行决策

只记录当前实现仍需遵守的取舍。阶段验收和已完成工作的证据见 [PR](https://github.com/semantic-craft/sonori/pulls?q=is%3Apr+is%3Amerged)，历史版本说明见 [Releases](https://github.com/semantic-craft/sonori/releases)。被新方案替代的决定从本页移除。

## 正文只在内存

用户要求办公时实时听进展，不保存回报历史。`EphemeralInbox` 与 `CoreState`（`crates/sonori-domain`）只在内存持有回报、播放队列、去重水位与简报便签；`StateBootstrap::save_domain_settings_atomically`（`crates/sonori-app`）只把 `DomainSettings`（`CURRENT_SCHEMA_VERSION = 5`）原子写入 `state.json`，绝不持久化回报正文、队列或 `SessionLocator` 路径。收件箱按会话保留最新 2 条、最多 15 个会话，待播与置顶不裁；重启清空回报、队列和去重游标。读取来源文件与保存正文是两件事：允许必要的只读增量读取，不复制会话。

拒收、解析与播报诊断（`HookStatus`、`DecodeDecision`、`AntigravityRejection` 如 `transcriptNotLog`、`IngestError`）同样不记正文，仅保留状态与原因代码，不写提示词、正文片段或密钥到磁盘。

语言检查共用 `TextLanguageCheck` 与 `MacosLanguageRecognizer`（基于 `sonori-macos-sys` 中的 `NLLanguageRecognizer`）：先识别全文；日语目标未通过且含平假名时，通过 `strip_proper_nouns_and_versions` 仅在识别副本去掉大写开头的拉丁专名／缩写和数字开头的版本号，再无约束识别，朗读正文不变。保留普通小写英文和汉字；无假名的短文本仍可能因无法确定语言而被拒。不得用强制日语语言提示放行（会把明确中文也判成日语）。语言代码仅是识别器判断，不等于真实模型语言的人工确认。

日语摘要若只有语言或长度不合规，先按纯文本译文边界核对响应结构，再由 `SummaryPipeline` 用同一摘要服务对已生成摘要作一次纯文本日语修正；不重发任务上下文或人设，不换 TTS、不放宽语言检查。修正要求保留结论、风险、未验证范围与判断事项，并留出字数余量；仍按原摘要长度、格式与语言检查，第二次失败就拒播。工具调用、拒绝、截断与异常格式不进入修正。只有这类错误增加至多一次请求，结果仍只在内存。

## 单一所有权

- `sonori-contract` 拥有权威 5 平台描述（`canonical_platforms`：`codex`、`deepseek-harness`、`antigravity`、`grok-bot`、`herdr`）、`SourcePreferences`、`PlatformLink`、`SpeakerIdentity` 与 `UserIntent`。新增来源默认关闭，关闭后不接收、不入队，阵容隐藏对应说话者。
- `sonori-domain` 拥有纯内存 `CoreState`、`EphemeralInbox`、`DomainSettings` 与 `CoreReducer`，统一承担收件箱准入、说话者归并（`resolve_speaker`）、音色继承（`resolve_voice`）、单所有者演绎裁决（`resolve_delivery`）与保留策略；昵称不作身份键，暂态监视器运行错误不写入 `DomainSettings`。
- `sonori-app` 通过 `AsyncResidentRuntime`、`spawn_source_watch_coordinator`、`LiveHostSession` 与暂态 `SourceRunState` 拥有异步常驻运行时、来源监视协程、凭据协调、事件摄取、编辑与音频工作线程（`spawn_editorial_worker`、`spawn_audio_worker`），并用 `PlaybackCancellation`（`audio_cancel_epoch`）拦截已取消或过时代数的合成／播放回调。
- `sonori-host-api` 导出版本化 C ABI（`include/sonori_client.h` 与 `libsonori_host_api.a`），经 `project_workbench` 生成带单调代次 `revision` 的只读快照（`WorkbenchSnapshot`、`LineupWallSnapshot`）并接收 `UserIntent`。宿主通过明确意图修改设置，平台默认声音与项目覆盖只存一份。

## 凭据与安装

语音与摘要共用 `sonori-macos-sys` 中 `CredentialVault` 的钥匙串访问、`raw_read_off_queue` 异步读取（`DEFAULT_READ_TIMEOUT` 5 秒超时）与串行写入锁 `mutation_queue_lock`；各自状态与刷新触发仍由运行时协调。钥匙串读取离开主线程，拒绝与超时经快照状态明确显示，不能将权限拒绝当成“缺失”后删除凭据。语音旧条目 ACL 修复限定在 `CredentialRepairTicket` 触发路径，隔离与 QA 模式切换为 `VerificationRuntime` 下的 `InMemoryKeychainBackend`。

日常安装必须沿用固定证书签名；`stable-sign-identity.sh` 找不到身份即失败，`app-lifecycle.py install` 拒绝 ad hoc 和更换已有身份。公开发行单独用 Developer ID、hardened runtime、公证与 stapling；日常安装为保留钥匙串信任继续使用 Apple Development，两者分开报告。生产版不编入开发凭据入口。

## 隔离验收与临时产物

统一通过 `app-lifecycle.py` 启动隔离实例：临时数据、独立偏好、内存凭据、固定 QA 标识、独占锁、随父进程退出及到期清理。首次引导只观察 fixture。旧包比源码早时拒绝运行，避免构建失败后误验旧包。显式指定的数据目录与原生报告保留给当次验收，交付后回收；只注销核实过的构建入口，不动日常 App。

测试不能通过“正在测试”推断供应商成功；fixture、真实服务、原生播放、人耳确认分别记录。历史证据不能充当新包验证。

## 播报与音色

所有智能体平台（`codex`、`deepseek-harness`、`antigravity`、`grok-bot`、`herdr`）对齐 Antigravity 原生通知模型：**全面取消回合开始与新会话自我介绍播报**，仅在会话／回合完成或需要用户确认时播报。`HookInstaller` 只注册 `Stop` 事件并自动清理历史 `UserPromptSubmit` 与 `PreInvocation`；所有解码器（Codex、Antigravity、DSH、Grok Bot、Herdr）及 `LiveHostSession::apply_ingest_batch` 不再产出或放行 `is_opening` 开场事件。

选音色沿语言 › 服务商 › 音色，已连接的服务商紧随系统声音排在未连接服务商之前，搜索框支持跨全部服务商匹配服务商名与音色；未连接的服务可浏览并原位弹窗连接。音色、播报风格（含补充风格要求）与播报篇幅独立；平台详情和阵容共用 `LineupVoiceDrawerView` 编辑器。完成回报采用**平时 0 开销、结束瞬间全对话零留存 O(1) 流式脉络提取 + 0ms 本地预分诊（可选 Gemini Decision API）与七档全文体播报编稿**：不在内存或磁盘保留完整对话；仅在 `Stop` 钩子或 DSH 新帧到达时用有界单行读取器（`read_bounded_jsonl_line`，单行缓冲上限 256 KiB）流式扫描会话，只把第 1 轮立项初衷、至多 3 条前序阶段脉络、本轮指令、关键动作、待确认问题与最终回复聚合成 `< 4 KiB` 的 `ConversationArc`，扫描结束立即释放缓冲。文本摘要／撰稿引擎对齐四家（OpenAI `gpt-5.6-luna`、`Gemini` `gemini-3.5-flash-lite` 走 `/v1/interactions`、`DeepSeek` `deepseek-flash`、`Qwen` `qwen-turbo`；Grok 仅保留语音 TTS 槽位，旧配置中的 `"grok"` 自动回退到 `Openai`），全部通过真实 system/developer 角色字段分离编稿指令与汇报材料。`triage` 预分诊在未开启云端开关、无 Gemini 密钥或 `v1beta/decisions` 1.5s 超时时自动运行 0ms 本地规则：第 2 轮及之后的确认、报错、判断或短回执默认剥离 `立项初衷=` 与 `已完成脉络=`，仅在首轮或重大里程碑汇总时保留。播报风格收口为七档封闭枚举 `BroadcastStyle`，按「纪实文体」（`standard` 标准、`serious` 新闻联播、`shape.action` 行动急电）与「角色口吻」（`huola` 干练掌柜、`sajiao` 元气捧场、`reviewer` 毒舌主审、`butler` 体面管家）两组统一管理，全面下线 `coquettish`／`sultry`、旧快捷预设卡片、单独的简报文风预设（`BulletinStylePreset`）及重复的抽屉演绎行；其中「标准」（`BroadcastStyle::Standard`）自动接入五档智能新闻分流（`BroadcastTier`：电讯快报、要务简报、晨间捷报、晚间案头、新闻联播），「新闻联播」（`Serious`）固定锁定 `XinwenLianbo` 并作为全仓唯一的《新闻联播》播音书面语与四字格规范真源，「行动急电」（`ShapeAction`）固定锁定 `ExecutiveBrief` 并使用电报式极简短句框架，其余四档角色口吻（干练掌柜、元气捧场、毒舌主审、体面管家）各自运行独立的角色编稿与声线规格；全局与说话者级补充风格要求经 `compose_style_custom_hint` 合并后同时注入语音口播、简报撰稿与云端 TTS。日语短讯保持上限 160 字、2 句与一次纯文本重写不变；其余语种短/中/长句数上限放宽为 6 / 8 / 12 句。

`sonori-macos-sys` 原生语音与网络桥接职责如下：系统声音由 `AvSpeechEngine`（`SonoriSpeechOperation <AVSpeechSynthesizerDelegate>`）配合 `NativeEventLoopBridge::pump_main_run_loop_briefly`（`CFRunLoopRunInMode`）驱动；HTTP 云端 TTS 由 `MacosHttpClient`（`SonoriHttpOperation <NSURLSessionTaskDelegate>` / `NSURLSessionDataTask`，禁用重定向）合成并交由 `MacosAudioPlayer`（`SonoriAudioPlayerOperation <AVAudioPlayerDelegate>`）播放；Qwen 与 EdgeTTS 流式／实时合成使用 `MacosWebSocket`（`NSURLSessionWebSocketTask`，`audio_ws.rs` 对 EdgeTTS 附带 `EdgeSecMsGecClock` 时钟偏移 403 单次重试）。**云端 TTS 失败绝不静默降级为系统声音**：`execute_cloud_tts_job` 遇 HTTP、WebSocket 或音频错误直接上报失败，不回退到 `AvSpeechEngine`。

语速缩放在每个服务商链路中只施加一次（`audio_ws.rs`）：`Openai`、`Grok`、`Minimax`、`Doubao`、`Qwen` 与 `EdgeTTS` 由服务端请求参数或 SSML 控速，播放器端固定 `player_rate = 1.0`；`Gemini` 与 `Mimo` 服务端不传语速，在客户端 `MacosAudioPlayer` 施加 `player_rate = resolved_rate`；`Deepseek` 服务端与客户端均固定 `1.0` 不可调，`LineupVoiceDrawerView` 界面禁用语速滑块并明确说明原因。

不能播的完成回报不静默：要求的摘要或翻译失败、正文与朗读语言不符、朗读语言与音色对不上或内容超长时，用该说话者绑定的音色念一句它的语言（中、日、英、韩；其他语言不念）的「〈说话者〉的回报没有播出」和原因类别（摘要或翻译／语言与音色／太长），然后照常标失败并保留原因。这句只试一次，不换声、不重试、不弹胶囊，回报不记为已开始，跳过它仍算失败；勿扰时段里和普通回报一样等到结束再念，音色本身不可用时不念。朗读原文语言时摘要失败照旧回退念原文。新平台的默认朗读语言不被建议音色接受时改为「跟随音色」；平台默认页与声音侧栏在两者不兼容时显示常驻提示。

DeepSeek 在语音播报、试听、语音摘要与静音简报撰稿中共用服务商凭据。文本请求使用 `deepseek-flash`，显式关闭默认思考模式；TTS 使用 `POST /v1/tools/tts`、`format: pcm`，解码 24 kHz／16 位／单声道 PCM 后封装 WAV，音色仅列官方 `stella`（海星）与 `tide`（暗潮）。按 180 字分块上限完整合成，HTTP 中断、服务错误与不完整 PCM 均报失败，不降级系统声音。依据：[语音合成](https://api-docs.deepseek.com/zh-cn/guides/tts/)、[模型](https://api-docs.deepseek.com/zh-cn/quick_start/pricing/)、[思考模式](https://api-docs.deepseek.com/zh-cn/guides/thinking_mode/)。

## 2026-10-20 · #273 平台声音只有一份配置

设置 › 平台与阵容 › 平台说话者共同读写 `DomainSettings.platform_defaults` 与 `DomainSettings.speaker_delivery`，经 `CoreState::resolve_voice` 与 `DomainSettings::resolve_delivery` 单一路径计算音色与播报风格，不再持有可覆盖平台默认音色的第二份状态；修改语速、音量或选择播报风格也经同一原子保存路径写入。音色与播报风格继续独立。项目默认跟随平台，只有主动选择才自定；移除自动错开开关与分配逻辑，项目可只恢复音色跟随而保留播报风格与朗读设置。已入队的声音快照维持不变。

依据：用户指出两个平台入口一边千问、一边 MiniMax，并确认“平台声音只保留一份配置，两个入口保持同步；项目默认跟随平台，需要时再单独设置”。

## 2026-10-21 · Grok Bot 以缓存监视重新接入

用户要求把 Grok Bot（桌面聊天 App，`com.anysphere.sand`）接回来，原话：「每个机器人都有自己的声音设置，实时播报，不存储任何记录」。这部分推翻 2026-10-20 去掉文件轮询的取舍，只对 Grok Bot：它的 Bot 跑在云端，本机没有 Hook 可装，客户端缓存是唯一能拿到回复的地方。

做法按现行 Rust 架构：平台 id 为 `grok-bot`，默认关闭；开启后由 `spawn_source_watch_coordinator` 调度 `grok_watcher`（`crates/sonori-app/src/grok_watcher.rs`），通过 `MacosFsEventWatcher`（CoreServices `FSEventStream`）只监视 `sand-client-persistence` 目录（没有定时轮询），并用 `open_relpath_regular_file_nofollow` 对目录与相对路径逐段执行 `openat(..., O_NOFOLLOW)` 只读打开（拒绝符号链接穿越与非普通文件），单文件上限 8 MiB。`GrokBotFeed`／`GrokBotDecoder` 只播名册上的私聊 Bot 最终文本回复（`send-message`），不播用户消息、`is_opening`／`started`、群聊或 Bot 间转发。只播开启之后时间戳的新条目，各 Bot 已读游标只在内存，重启从那一刻起算。条目经 `RuntimeEvent::SourceIngest` 进入 `LiveHostSession::apply_ingest_batch` 与 `CoreState::apply`，以 `SpeakerIdentity { source: "grok-bot", session_id: "bot:<id>" }` 区分说话者，`state.json` 只保存说话者配置，不存回复。

依据：用户要求；Grok Bot 0.72.1 本机缓存结构（只看字段名，未读对话内容进仓库）。

## 2026-10-21 · #283 Herdr 只播状态

Herdr 是终端里跑多个编码智能体的工作区，只提供窗格状态（`idle`／`working`／`blocked`／`done`），不带回复正文。依 `播报与音色` 约束，当前版本只在回合完成或需要确认时播报（取消开始播报）：`HerdrPaneStatus::Working` 只在内存记录 `in_turn = true` 返回 `None`，仅 `Blocked` 与 `in_turn` 下的 `Idle | Done` 产出完成或确认事件（`is_opening = false`）。`codex`、`agy`、`antigravity`、`dsh`、`deepseek`（`NATIVE_HOOKED_AGENTS`）与子智能体在 Herdr 中跳过，避免重复播报；说话者按 `SpeakerIdentity` 会话键 `<agent>|<project_key>` 区分。

做法：平台 `herdr` 默认关闭，开启后 `herdr_watcher`（`crates/sonori-app/src/herdr_watcher.rs`）以非阻塞 `UnixStream` 连接 `~/.config/herdr/herdr.sock`，借助 `sonori-macos-sys` 的 POSIX `WakePipe` + `poll_fds` 实现可瞬时中断的等待循环；socket 缺失时用 `MacosFsEventWatcher` 监视非符号链接祖先目录，不轮询。只发 `events.subscribe` 与 `agent.list`，不装插件、不写配置、不发按键；开启或重连只对齐当前基线不补播，`events_lost` 时重对齐。`HerdrFeed` 对产出事件设置类型化标记 `IngestEvent.prepared_status = true`，使 `CoreReducer`（`refine_bulletin` 为 false）与 `prepare_news_broadcast_text`／`spawn_editorial_worker` 旁路简讯提炼与摘要 LLM 重写，直接朗读状态短句；`done → idle`（用户看过）不重复，`blocked → working` 仅续接同一回合不开场。

依据：#283；Herdr 0.9.5 文档与源码（`src/api/subscriptions.rs` 状态订阅需带 `pane_id`；`src/app/api_helpers.rs` 中 `done` 为未查看的 `idle`）；本机 Herdr 0.9.3 实测应答格式。

## 2026-10-21 · 平台详情直接设置说话者声音

设置 › 平台的详情页在「接收」正下方置顶「默认音色与朗读」，默认展开「选择默认音色」并带跨服务商搜索与试听，「恢复默认」为按钮，不再藏在页面底部或开关后面。下方「说话者」段列出该平台的平台说话者与项目说话者（Grok Bot 每个 Bot、Herdr 每个智能体 × 项目），每行显示「播报风格 · 音色」，点开即阵容侧栏同一个 `LineupVoiceDrawerView`（以表单弹出），可选音色、播报风格（含补充要求）和播报篇幅。

依据：用户在平台详情找不到人设与服务商音色设置（#371）。两个入口写同一份核心状态，避免双份所有权。

## 2026-10-21 · 说话者详情分成四段，组合行折叠

用户反映说话者详情（阵容侧栏与平台详情弹出的同一个 `LineupVoiceDrawerView`）不知道该点哪里，且二次确认多余（#371）。

做法：顶部分段控件分「声音／播报／对话／高级」，「对话」只在平台与项目说话者显示。「当前组合」置顶，恢复默认放到标题右侧；音色、播报风格、播报篇幅三行收起时只显示「标签 当前值 来源角标」，整行是按钮，一次只展开一行，默认展开第一行「音色」及其内部的「选择音色」。展开「播报风格」可按「纪实文体／角色口吻」点选风格并填写补充要求，点击即刻生效，不设二次确认；语速与音量滑块直接显示等宽数值与单位（`1.0×`、`100%`）。

依据：优先直达音色配置并消除可逆操作的二次确认（#371）；Apple HIG 设置行「名称 · 当前值」。组合行不用两层系统 `DisclosureGroup`，避免 AXPress 下内外层折叠状态互相干扰。

## 2026-10-21 · DSH 无插件只读监听（#290）

Desktop 官方 API 在 0.2.1-rc.2 外部访问返回 401，改为文件变化通知驱动的增量 V4 JSONL／Zstandard 帧读取：`dsh_watcher`（`crates/sonori-app/src/dsh_watcher.rs`）借助 `MacosFsEventWatcher` 仅建立基线并只读新帧，打开目录与相对文件路径时通过 `open_relpath_regular_file_nofollow` 逐段 `openat(..., O_NOFOLLOW)` 防符号链接劫持，不保存正文与会话副本。只播完成与需确认语义（`turn/end` 且 `reason.kind == "completed"`、`approval/asked`、`ask_user_question`），不播 `is_opening` 开场；游标、去重水位和最多 32 个活动回合只在内存，fork 前缀、子任务与中断不播，半帧等待完整后再处理。

帧解压使用 `DshNodeZstdHelper`（`crates/sonori-ingest/src/dsh_zstd_helper.rs`，替代早先的 `dlopen` `libzstd`）：调用已安装 DSH Desktop 随附 Mach-O Node（`node:zlib` `zstdDecompressSync`），拒绝符号链接路径，配专用 `sonori-dsh-zstd-io` I/O 线程与 5 秒有界超时（`HELPER_IO_TIMEOUT`），不加载 DSH profile、模型凭据或插件。固定上限为 8192 个会话文件、单帧解压 16 MiB、最终正文 256 KiB；V4 读取或解压错误记录到 `SourceRunState`（仅内存与快照展示），不污染 `DomainSettings`。当前只观察默认 `~/.dsh/sessions`。

## 2026-10-22 · 状态、动作与反馈同源

走查 #303、#305–#322、#325、#328 后定下的界面约束，适用于菜单栏面板、设置各页、阵容与声音侧栏：

- 可见状态文字、按钮动作和 AX 值从同一模型投影推出（`WorkbenchSnapshot`、`PlaybackPhase`、`PlatformLink.label`、`PlatformLinkState`、`ProviderConnectionState`、`LineupWallSnapshot`、`SuzuBellState`）；视图不私藏状态副本，不解析文案。
- 一行一个主动作，由状态决定；偶发动作收进菜单，移除 Hook 这类破坏性动作用原生 alert 二步确认，取消为默认键。
- 每个动作有自己的结果：成功与失败分开显示，失败写原因并给可做的下一步；禁用控件旁写明原因。
- 定时静音与手动／时段勿扰互不改写；Hook 安装状态在安装或移除后随快照同帧更新。
- `.accessibilityIdentifier` 只放在无障碍元素上，不放在会遮蔽子元素标识的 `Group` 或普通容器上。

依据：用户 2026-10-22 指出已接入 Mac 仍被要求「设置平台」；参考固定状态词表、单动作行与逐动作反馈机制。

## 2026-10-22 · Antigravity 桌面 App 2.x 的回合边界

用户要求支持 Antigravity 桌面 App（`com.google.antigravity`）。App、IDE 与 `agy` 共用 `~/.gemini/config/hooks.json` 与名为 `sonori` 的 `Stop` Hook（App 2.6.0 起运行自定义 Hook）。命令载荷不带正文，按给定 `transcriptPath` 只读流式扫描本会话 `brain/<会话>/.system_generated/logs/`：

- 优先从字节 0 流式扫描精简 `transcript.jsonl`（单行上限 256 KiB，超长工具输出行原地排水不扩堆），缺顶层 `cwd` 时从 `<user_information>` 提取工作区路径；仅当回复在 `truncated_fields` 中标出 `content` 截断时，才按 `step_index` 流式扫描 `transcript_full.jsonl` 补全正文并立即释放缓冲。
- 回复取最后一次工具调用之后的 `PLANNER_RESPONSE`；`terminationReason` 为取消、`HALT`、出错或 `MAX_*`，或 `error` 非空时不播。`fullyIdle` 不过滤，同一回复第二次 `Stop` 由去重吞掉。
- 子代理与需确认状态：过滤含 `parentConversationId` 的子代理载荷，并在 `Stop`／`ActionRequired` 时提取 `waitingSteps` 或末尾 `ask_question` 作为需确认播报；`scripts/verify-antigravity.py` 在精简环境（仅保留 `PATH`、`HOME`、`TMPDIR`、`LANG`）中严格离线运行，在临时目录通过 `--pipeline-fixture` 验证隔离 Antigravity Hook 投递、`ask_question` 提取与子代理屏蔽。
- 回合身份含提示词 `step_index`；载荷缺字段或日志路径不在允许范围内时，仅在内存与诊断状态记录原因代码（如 `AntigravityRejection::TranscriptNotLog`）和顶层字段名，绝不落盘正文或原始字段值。

依据：Antigravity App 2.25.0 会话日志格式、`EXECUTOR_TERMINATION_REASON_*` 枚举、[官方 Hooks 文档](https://antigravity.google/docs/hooks)与真实拒收日志字段分析（#341）；未读取真实 `~/.gemini` 对话正文。

## 平台范围与品牌图标

当前支持 `codex`、`deepseek-harness`、`antigravity`、`grok-bot`、`herdr`。Cindy 已移除；接收端拒收其回报，旧来源设置随状态加载／清理流程剔除，不再分发插件。

平台图标使用随 SwiftPM 模块 bundle 打包的原始图形：Codex 沿用 OpenAI 标志，其余四个平台使用各自 macOS App 的图标；服务商沿用原有品牌矢量标志，不替换为通用 SF Symbol，不依赖用户是否安装对应 App。

## 2026-11-11 · 静音新闻简报模式与单会话便签跳回

新增静音文本播报模式（`BroadcastMode::SilentBulletin` 及组合模式 `VoiceAndBulletin`），解决不便出声场景下瞬时胶囊易错过且无法定位原对话的问题：

1. **撰稿与合成正交解耦**：新闻撰稿运行在 `spawn_editorial_worker`（`sonori-editorial-worker` 线程，调用 `BulletinPipeline`、`triage` 预分诊与 `SummaryPipeline`），采用固定三栏纯文本版式（标题／导语／要点）并在有语音播报时可选附加 `口播：` 行承载人设化口语（播报优先采用 `spoken`，缺省时回退清洗后的 `lead`），支持四家撰稿引擎（OpenAI / Gemini Interactions / DeepSeek / Qwen）、用户自定义文风提示词与可选 Gemini Decision API（`gemini-decision-1`）1.5s 超时预分诊，带无密钥确定性提炼与 0ms 本地裁剪兜底；`SilentBulletin` 完全旁路 TTS 与音频队列（零语音请求、零配额消耗），并在菜单栏铃铛（`SuzuBellState::SilentBulletin`）与面板显式标示。
2. **按会话归并、点按跳回不消失**：`EphemeralInbox.bulletin_board` 以 `ConversationKey`（平台 + 会话 ID）而非项目说话者去重，同仓库并发会话各自成笺，同会话新回合原地替换；同屏上限 3 或 4 张，满额来新未读时优先把已跳转便签退入 `+N 待阅` 折叠栏。点击便签触发 `MacosSessionFocusBackend`（Herdr 窗格聚焦、tmux 窗格、Codex 桌面深链、IDE 工作区路径唤醒、终端 TTY 定位）并将便签标为 `Visited` 留存不消失；`SessionLocator` 与简报正文仅驻留内存，绝不写入 `state.json` 或跨 C ABI 泄漏本地路径。
3. **双锚点不抢焦点面板**：`BulletinPanel` 保持 `.nonactivatingPanel` 与 `canBecomeKey == false`，配合 `FirstMouseHostingView` 首击直达与 `constrainFrameRect` 刘海贴合，支持「灵动岛微章」与可拖拽「屏幕角落便签栈」切换。

## 2026-11-09 · 对齐 MSIME 的纯 Rust 内核 + C ABI + 原生 AppKit/SwiftUI 宿主架构

放弃并彻底删除 `gpui-kit` 实验视图层（`crates/sonori-ui`）及全部 GPUI 依赖，不保留兼容代码。架构对齐 [`metasequoiaime/msime`](https://github.com/metasequoiaime/msime) 及同源仓库（`kotone`、`koe`）的三层边界（见 [ARCHITECTURE.md](ARCHITECTURE.md)）：

1. **纯 Rust 业务、系统桥与运行时内核（`crates/`）**：`sonori-contract`、`sonori-domain`、`sonori-ingest`、`sonori-audio`、`sonori-macos-sys`、`sonori-app` 承担 100% 平台摄取、说话者归并、音色与演绎继承、摘要与简报管道、钥匙串串行读写、`NLLanguageRecognizer`、`AVSpeechSynthesizerDelegate` + `CFRunLoopRunInMode`、`NSURLSessionDataTask` + `AVAudioPlayerDelegate`、`NSURLSessionWebSocketTask`、CoreServices `FSEventStream` + 逐段 `openat(..., O_NOFOLLOW)` 以及 POSIX `WakePipe` + `poll_fds`；所有 `.rs` 单文件硬上限 `<= 800` 行，零 UI 框架依赖。
2. **版本化 C ABI 宿主桥（`crates/sonori-host-api/`）**：导出 `include/sonori_client.h` 与 `libsonori_host_api.a`，宿主与内核只经带单调代次（`revision`）的只读投影快照与 `UserIntent` 交互。
3. **macOS 原生双轨宿主（`platforms/macos/`）**：**AppKit** 负责常驻菜单栏 `NSStatusItem`（六态矢量铃铛 `SuzuGlyph`：`quiet`、`speaking`、`pending`、`paused`、`doNotDisturb`、`silentBulletin`）、不抢焦点的顶部胶囊 `CapsulePanel`、便签栈 `BulletinPanel`、`MenuBarPanel` 及 Dock 显隐策略（`NSApp.setActivationPolicy`）；**SwiftUI** 负责阵容墙 `LineupWallView`、四段折叠声音抽屉 `LineupVoiceDrawerView`、设置窗 `ShellSettingsView` 与首次引导 `OnboardingView`，所有 `.swift` 单文件上限 `<= 500` 行，绝不引入 `WKWebView`/`loadHTMLString` 或重复实现业务逻辑。

## 2026-11-15 · 关于面板与原生 GitHub Releases 自动更新

为满足常驻菜单栏应用独立生命周期管理并避免引入外部更新框架，确立原生更新体系：

1. **零第三方依赖与严格传输边界**。不引入 Sparkle、curl 或外部网络 crate。`sonori-app::updater` 运行独立后台更新工作线程，网络通信复用 `sonori-macos-sys::MacosHttpClient`，主机白名单严格限定 GitHub 官方发布域名与 `443` 端口，最多允许 5 跳 HTTPS 重定向并拒绝用户信息与协议相对路径；在解包前比对 SHA-256 摘要，仅在专属 `0700` 临时目录内解包并拒绝符号链接越界。
2. **代码签名、公证与指定要求门禁**。通过 `codesign -dv`、`-r-` 与 `spctl` 校验运行中 App 与候选包的签名证据。仅当候选包持有合法 Developer ID 证书、通过公证评估且指定要求与已安装版本一致时才允许原位替换；隔离验收、只读卷、非标准路径、Ad-hoc 或本地 Apple Development 签名自动锁定原位替换并提供明确说明。
3. **原子安全替换与压缩归档备份**。替换前校验包体与父目录可写性，先将当前 App 打包为 `.Sonori-backups/backup-<timestamp>-<pid>.zip` 并保留最近 3 份备份以规避 LaunchServices 重复注册，再通过 `/usr/bin/lockf` 锁定 `.sonori-install.lock` 执行同卷原子替换、注销暂存包注册并在干净登录环境中重启。
4. **同源快照与关于页呈现**。更新状态机与持久化的 `auto_check_updates` 开关统一纳入 `WorkbenchSnapshot.settings.about`。设置窗口新增「关于」面板 `AboutSettingsView`，展示程序包路径、版本号、架构、开源许可与更新进度；主菜单「关于 Sonori」「检查更新…」、状态栏右键菜单及菜单栏面板顶部更新提示条同源驱动。
