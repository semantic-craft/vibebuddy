# VibeBuddy 现行决策

只记录当前实现仍需遵守的取舍与架构不变量。历史版本说明见 [Releases](https://github.com/semantic-craft/vibebuddy/releases)。

## 架构分层与单一所有权

对齐 [`msime`](https://github.com/metasequoiaime/msime) 的三层结构（详见 [ARCHITECTURE.md](ARCHITECTURE.md)），业务状态由纯 Rust 内核唯一拥有：

1. **纯 Rust 业务与系统桥内核（`crates/`）**：
   - `sonori-contract` 作为叶子契约，拥有权威 5 平台描述（`codex`、`deepseek-harness`、`antigravity`、`grok-bot`、`herdr`）、`SpeakerIdentity` 与 `UserIntent`。
   - `sonori-domain` 拥有纯内存 `CoreState`、`EphemeralInbox` 与 `CoreReducer`，统一承担收件箱准入、说话者归并（`resolve_speaker`）、音色继承（`resolve_voice`）与单所有者演绎裁决（`resolve_delivery`）。
   - `sonori-app` 拥有异步常驻运行时 `AsyncResidentRuntime`、`LiveHostSession`、凭据协调与工作线程，并用 `PlaybackCancellation`（`audio_cancel_epoch`）拦截已取消或过时代数的合成与播放回调。
   - `sonori-macos-sys` 封装钥匙串串行读写、`NLLanguageRecognizer`、`AVSpeechSynthesizerDelegate`、`NSURLSessionDataTask`、`NSURLSessionWebSocketTask`、FSEvents 与 POSIX `WakePipe`。
   - 所有 `.rs` 单文件硬上限 800 行，零 UI 框架依赖。
2. **版本化 C ABI 宿主桥（`crates/sonori-host-api/`）**：
   - 导出 `include/sonori_client.h` 与静态库，宿主与内核只经带单调代次 `revision` 的只读投影快照与 `UserIntent` 交互。
3. **macOS 原生双轨宿主（`platforms/macos/`）**：
   - AppKit 负责常驻菜单栏 `NSStatusItem`（六态矢量铃铛 `SuzuGlyph`）、不抢焦点覆层 `CapsulePanel` 与便签栈 `BulletinPanel`。
   - SwiftUI 负责阵容墙 `LineupWallView`、声音抽屉 `LineupVoiceDrawerView`、设置窗 `ShellSettingsView` 与引导 `OnboardingView`。
   - 所有 `.swift` 单文件上限 500 行，禁止引入 `WKWebView` 或 `loadHTMLString`。

## 正文只在内存与语言检查

- **纯内存持有**：用户要求实时听进展，不持久化回报历史。`EphemeralInbox` 与 `CoreState`（`crates/sonori-domain`）只在内存持有回报、播放队列与去重水位；`StateBootstrap::save_domain_settings_atomically`（`crates/sonori-app`）只把 `DomainSettings`（`CURRENT_SCHEMA_VERSION = 5`）原子写入 `state.json`，绝不持久化回报正文、队列或 `SessionLocator` 路径。
- **收件箱容量**：按会话保留最新 2 条、最多 15 个会话，待播与置顶不裁；重启清空回报、队列与去重游标。
- **诊断不存正文**：拒收与解析诊断（`HookStatus`、`DecodeDecision`、`AntigravityRejection` 如 `transcriptNotLog`、`IngestError`）仅保留状态与原因代码，不写正文片段、提示词或密钥到磁盘。
- **双重语言检查**：共用 `TextLanguageCheck` 与 `MacosLanguageRecognizer`（基于 `NLLanguageRecognizer`）。先全文识别；日语目标未通过且含平假名时，通过 `strip_proper_nouns_and_versions` 仅在识别副本剔除大写拉丁专名与版本号后再次无约束识别，朗读正文不变；保留普通小写英文和汉字，无假名短文本不使用强制日语提示放行；语言代码仅代表识别器输出，不等于模型真实语言的人工确认。
- **日语单次修正**：日语摘要若语言或长度不合规，由 `SummaryPipeline` 用同一服务对已生成摘要作一次纯文本日语修正；不重发任务上下文，不换 TTS、不放宽语言检查。修正要求保留结论、风险、未验证范围与判断事项；第二次失败直接拒播。工具调用、拒绝与截断不进入修正。

## 平台收件与摄取安全

所有平台（`codex`、`deepseek-harness`、`antigravity`、`grok-bot`、`herdr`）全面取消回合开始与新会话自我介绍播报，仅在会话或回合完成、或需要确认时播报。`HookInstaller` 只注册 `Stop` 事件并自动清理历史 `UserPromptSubmit` 与 `PreInvocation`，所有解码器不产出或放行 `is_opening` 开场事件。移除的 Cindy 载荷直接拒收并剔除旧配置；平台图标使用 bundle 内置的原始 `.icns` 与品牌矢量图，不替换为通用 SF Symbol：

- **Codex**：一键安装 Hook，正文随 Hook 载荷送达。
- **DeepSeek Harness**：只读增量监听 `~/.dsh/sessions`，使用 `open_relpath_regular_file_nofollow` 逐段 `openat(..., O_NOFOLLOW)` 防符号链接劫持。只播完成与需确认（`turn/end` 且 `reason.kind == "completed"`、`approval/asked`、`ask_user_question`）；游标、去重水位与最多 32 个活动回合只在内存，fork 前缀、子任务与中断不播，半帧等待完整后再处理；帧解压使用 `DshNodeZstdHelper` 调用 DSH Desktop 随附 Mach-O Node 的 `node:zlib`（`HELPER_IO_TIMEOUT` 5 秒超时），上限 8192 个会话文件、单帧解压 16 MiB、正文 256 KiB；错误记入 `SourceRunState`，不污染 `DomainSettings`。
- **Antigravity**：App 2.6.0 起、IDE 与 agy 共用 `~/.gemini/config/hooks.json` 与 `Stop` Hook（参考 [官方 Hooks 文档](https://antigravity.google/docs/hooks)）。优先从字节 0 流式扫描精简 `transcript.jsonl`（单行上限 256 KiB），缺顶层 `cwd` 时回退从 `<user_information>` 提取；仅在 `truncated_fields` 标出 `content` 截断时按 `step_index` 流式扫描 `transcript_full.jsonl` 补全正文；回复取最后一次工具调用后的 `PLANNER_RESPONSE`；过滤子代理（含 `parentConversationId`）与取消、`HALT`、出错、`MAX_*`；`fullyIdle` 去重吞掉，提取 `waitingSteps` 或末尾 `ask_question` 作为需确认播报，回合身份含 `step_index`；`scripts/verify-antigravity.py` 严格离线验证 pipeline fixture。
- **Grok Bot**：FSEvents 监视客户端缓存目录（无定时轮询），通过 `open_relpath_regular_file_nofollow` 只读打开，单文件上限 8 MiB。只播名册上私聊 Bot 最终文本回复（`send-message`），不播用户消息、群聊或转发；只播开启之后时间戳的新条目，各 Bot 游标驻留内存；说话者标识为 `SpeakerIdentity { source: "grok-bot", session_id: "bot:<id>" }`。
- **Herdr**：非阻塞 `UnixStream` 连接 `~/.config/herdr/herdr.sock`，配合 `WakePipe` + `poll_fds` 瞬时中断；socket 缺失时用 `MacosFsEventWatcher` 监视非符号链接祖先目录；只发只读 `events.subscribe` 与 `agent.list`，`events_lost` 时重对齐；说话者按 `<agent>|<project_key>` 区分；`NATIVE_HOOKED_AGENTS`（`codex`、`agy`、`antigravity`、`dsh`、`deepseek`）与子智能体跳过防重复；只播窗格状态（`Blocked` 与 `in_turn` 下的 `Idle | Done` 产出事件），`done -> idle` 不重复，`blocked -> working` 仅续接同一回合；设置类型化标记 `IngestEvent.prepared_status = true` 旁路摘要 LLM，直接朗读状态短句。

## 播报风格、脉络编稿与语音合成

- **流式脉络提取**：完成回报采用全对话零留存 O(1) 流式脉络提取，`read_bounded_jsonl_line`（单行缓冲上限 256 KiB）将立项初衷、至多 3 条前序脉络、本轮指令与最终回复聚合成小于 4 KiB 的 `ConversationArc`。
- **撰稿引擎支持**：支持 OpenAI（`gpt-5.6-luna`）、Gemini（`gemini-3.5-flash-lite` 走 `/v1/interactions`）、DeepSeek（`deepseek-flash`）、Qwen（`qwen-turbo`；Grok 仅保留语音 TTS 槽位，旧配置中的 `"grok"` 自动回退 OpenAI），通过真实 system/developer 角色分离编稿指令。
- **分诊与播报风格**：0ms 本地 `triage` 预分诊（可选 Gemini Decision API 1.5s 超时回退）在第 2 轮及之后剥离初衷与重复脉络。播报风格收口为七档封闭枚举 `BroadcastStyle`：纪实文体（`standard` 标准、`serious` 新闻联播、`shape.action` 行动急电）与角色口吻（`huola` 干练掌柜、`sajiao` 元气捧场、`reviewer` 毒舌主审、`butler` 体面管家）。
- **风格真源与篇幅**：「标准」（`BroadcastStyle::Standard`）接入五档智能新闻分流（`BroadcastTier`：电讯快报、要务简报、晨间捷报、晚间案头、新闻联播）；「新闻联播」（`Serious`）固定锁定 `XinwenLianbo` 并作为全仓唯一的正式播音书面语与四字格规范真源；「行动急电」（`ShapeAction`）固定锁定 `ExecutiveBrief`；全局与说话者补充要求经 `compose_style_custom_hint` 合并注入。日语短讯上限 160 字、2 句与一次纯文本重写；其余语种短/中/长句数上限为 6 / 8 / 12 句。
- **网络边界与云端合成**：`MacosHttpClient` 禁用重定向，对 EdgeTTS 附带 `EdgeSecMsGecClock` 403 单次重试。云端 TTS 失败绝不静默降级为系统声音，遇错直接上报失败。
- **语速缩放单次施加**：Openai、Grok、Minimax、Doubao、Qwen、EdgeTTS 服务端控速；Gemini、Mimo 在客户端 `MacosAudioPlayer` 施加；DeepSeek 服务端与客户端均固定 1.0 不可调，抽屉禁用语速滑块并说明原因。
- **未播回报口播提示**：不能播的完成回报（要求的摘要或翻译失败、正文语言不符、音色不匹配或超长）用绑定音色念一句中、日、英、韩的「〈说话者〉的回报没有播出」和原因类别，只试一次，不换声、不重试、不弹胶囊、不记已开始；勿扰时段延后播报，绑定音色不可用时不念；朗读原文语言时摘要失败回退念原文；新平台默认语言与音色不兼容时切换为「跟随音色」。
- **DeepSeek 统一协议**：语音播报、试听、语音摘要与静音简报共用凭据。文本用 `deepseek-flash` 关闭思考模式；TTS 走 `POST /v1/tools/tts`、`format: pcm`，解码 24 kHz 16 位单声道 PCM 封装 WAV，音色为 `stella` 与 `tide`，180 字分块合成。参考 [语音合成](https://api-docs.deepseek.com/zh-cn/guides/tts/)、[模型](https://api-docs.deepseek.com/zh-cn/quick_start/pricing/)、[思考模式](https://api-docs.deepseek.com/zh-cn/guides/thinking_mode/)。

## 界面投影与交互约束

- **单一所有权**：设置平台页与阵容平台说话者共同读写 `DomainSettings.platform_defaults` 与 `DomainSettings.speaker_delivery`，经 `CoreState::resolve_voice` 与 `DomainSettings::resolve_delivery` 单一路径计算音色与播报风格，平台默认声音与项目覆盖只存一份。项目默认跟随平台，主动选择才自定。
- **说话者抽屉折叠**：阵容侧栏与平台详情共用 `LineupVoiceDrawerView`，分「声音／播报／对话／高级」四段。选音色沿「语言 › 服务商 › 音色」，已连接排在未连接前，支持跨服务商搜索与原位连接。当前组合置顶，音色、播报风格、播报篇幅三行逐项展开，一次只展开一行，消除二次确认；组合行避免使用双层系统 `DisclosureGroup`，防止 AXPress 下内外折叠状态互相干扰。
- **状态、动作与反馈同源**：可见文字、按钮动作和 AX 值从同一模型投影（`WorkbenchSnapshot`、`PlaybackPhase`、`PlatformLink.label`、`PlatformLinkState`、`ProviderConnectionState`、`LineupWallSnapshot`、`SuzuBellState`）。一行一个主动作，禁用控件说明原因；移除 Hook 等破坏性动作使用原生 alert 二步确认，取消键为默认；定时静音与手动或计划勿扰互不改写。
- **叶节点无障碍标识**：`.accessibilityIdentifier` 仅放在无障碍叶子元素上，绝不放在会遮蔽子元素标识的 `Group` 或外层容器上。

## 静音简报与单会话便签

- **静音新闻简报**：`BroadcastMode::SilentBulletin` 与 `VoiceAndBulletin` 由 `spawn_editorial_worker` 驱动，固定三栏纯文本版式（标题／导语／要点），可选附加 `口播：` 行；`SilentBulletin` 完全旁路 TTS 与音频队列，零配额消耗。
- **按会话归并与聚焦跳回**：`EphemeralInbox.bulletin_board` 按 `ConversationKey`（平台 + 会话 ID）归并，同屏上限 3 或 4 张，满额折入 `+N 待阅`。点击便签触发 `MacosSessionFocusBackend`（Herdr 窗格、tmux、Codex 桌面深链、IDE 工作区、终端 TTY 定位），便签标为 `Visited` 留存不消失；`SessionLocator` 与简报正文仅驻留内存，绝不持久化或跨 C ABI 泄漏本地路径。
- **双锚点不抢焦点面板**：`BulletinPanel` 保持 `.nonactivatingPanel` 与 `canBecomeKey == false`，配合 `FirstMouseHostingView` 首击直达与 `constrainFrameRect` 刘海贴合。

## 凭据安全、签名与隔离验收

- **凭据与钥匙串访问**：`sonori-macos-sys` 中 `CredentialVault` 将全部服务商 API Key 合并存入单一 JSON 钥匙串条目（`com.vibebuddy.mac.credentials`，标签 `VibeBuddy Credentials`，首次升级自动从旧版 `com.sonori.agentvoice.credentials` 迁入），离开主线程执行异步读取（`DEFAULT_READ_TIMEOUT` 5 秒超时）并配合串行锁 `mutation_queue_lock`。遇到拒绝、超时或损坏时立即短路，绝不覆盖兄弟密钥。
- **ACL 替换、旧版迁移与隔离凭据**：`KeychainBackend` 移除 `SecItemUpdate`，每次写入均通过 `SecItemDelete` + `SecItemAdd` 刷新 ACL，失败时回滚或保留内存恢复态；无感 `item_exists` 探测旧 `com.sonori.agentvoice.*` / `voice.*` / `text-service` 条目并自动迁入；`KeychainStoragePolicy` 在持有 `keychain-access-groups` 与 Profile 前默认使用传统文件钥匙串；隔离与 QA 模式切换为 `VerificationRuntime` 下的 `InMemoryKeychainBackend`，生产版不编入开发凭据入口。
- **签名与日常安装**：签名身份与 Provisioning Profile 匹配统一由 `scripts/resolve-signing.py` 裁决，硬性校验签名证书 SHA-1 属于 Profile 的 `DeveloperCertificates`、Direct/Dev 类型匹配、有效期与非 Direct Profile 的本机 UDID，绝不嵌入失配 Profile。`stable-sign-identity.sh`、`build-app.sh`、`notarize-release.sh` 与 `app-lifecycle.py install` 均复用该单一真相源并拒绝 ad-hoc 签名或更换已有日常身份；公开发行强制校验 Developer ID、Direct Profile、CloudKit/Keychain entitlements、公证与 stapling。
- **隔离验收**：统一通过 `app-lifecycle.py` 启动独立 QA 实例，使用临时数据、独立偏好、内存凭据与独占锁，退出即自动清理。首次引导只观察 fixture。旧包比源码早时拒绝运行；测试不能从“正在测试”推断成功，fixture、真实服务、原生播放与人耳确认四者分别记录。

## 原生 GitHub Releases 自动更新

- **网络边界与安全解包**：`sonori-app::updater` 运行独立后台更新线程，复用 `MacosHttpClient`。主机白名单严格限定 GitHub 官方域名（`semantic-craft/vibebuddy`）与 443 端口，最多 5 跳 HTTPS 重定向，拒绝用户信息与协议相对路径；解包前比对 SHA-256 摘要，在专属 0700 临时目录内解包并拒绝符号链接越界。
- **签名门禁与更新锁定**：通过 `codesign` 与 `spctl` 校验候选包 Developer ID 证书、公证状态与指定要求一致性；只读卷、非标准路径、双重日常安装、隔离 QA、Ad-hoc 签名或本地 Apple Development 签名自动锁定应用内原位替换并说明原因。
- **原子替换与备份**：替换前在同级 `.VibeBuddy-backups` 生成 `.zip` 备份并保留最近 3 份，通过 `/usr/bin/lockf` 锁定 `.sonori-install.lock` 原子替换，注销暂存包 LaunchServices 注册并在干净登录环境中重启。
- **关于面板同源呈现**：更新状态机与 `auto_check_updates` 开关统一纳入 `WorkbenchSnapshot.settings.about`，由 `AboutSettingsView` 呈现，与菜单栏更新提示同源驱动。

## 常驻性能与增量投影

- **增量投影与状态树分层**。宿主使用 `SurfaceStore<T>` 配合 `WorkbenchSurfacePatch` 管理界面投影。C ABI 经 `sonori_runtime_poll_surface_patch_json` 仅按脏位标记序列化并下发发生变更的子面板快照，未变更的子树在宿主原位保留，避免全量 JSON 序列化与重复解码。
- **无空转事件驱动唤醒**。后台运行时通过 POSIX `WakePipe` 管道配合原生 GCD `DispatchSourceRead` 触发事件唤醒。通道静默时无定时轮询唤醒主线程，CPU 占用维持在零水位。
- **窗口内容及时卸载**。阵容与设置等大窗口关闭时通过 `unmountShellWindowContent` 立即卸载 SwiftUI 视图树并释放内存，仅在窗口再次呼出时重新挂载。
- **异步路径探测**。工作区根目录与平台凭据路径由 `PathProber` 异步探测，探测结果经代次缓存，绝不在界面主线程执行文件系统系统调用。
- **控件缓冲与平滑持久化**。用户界面频繁调节滑块或编辑文本时分别由 `ThrottledSliderModel` 与 `DebouncedTextControls` 聚合防抖状态，提交后经 `SettingsPersister` 异步防抖刷盘，防止磁盘 I/O 阻塞交互响应。
- **会话池与二进制流式路由**。网络层复用共享短暂 `NSURLSession` 连接池，保持长连接并抑制重复握手；云端 TTS 音频帧直接路由二进制流，避免 base64 转换与内存膨胀。
- **编译优化与静态门禁**。正式构建在 `[profile.release]` 强制开启 `opt-level = 3`、`lto = "thin"`、`codegen-units = 1` 与 `panic = "unwind"`；持续集成与预提交硬性执行 `cargo clippy -- -D warnings`，无特例注解。
