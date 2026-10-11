# Sonori UI v1 实现规格（2026-10-12 用户已批准）

日期：2026-10-12　依据：`prototype/ui-directions/variant-a.html`（骨架）+ `variant-b.html`（阵容卡片墙；三方案入口 `prototype/ui-directions/index.html`），以及 Sonori 仓库现有代码（只读核对）。

## 1. 目标与不做

**目标一句话：** Sonori 变成一个常驻菜单栏的小工具：团队 bot 有进展时，普通完成响一声这个 bot 自己的提示音，里程碑用这个 bot 自己的声音完整读出来；换声音、配服务商都在两个小窗口里做完。

**v1 不做：**
- C 方案的对话流 / 浮动 HUD（以后做成「历史」页或可选开关）；
- 读图、读附件、读绘图；
- 声音克隆、实时对话、麦克风；
- 云同步、账号体系、Developer ID 签名和公证（仍按 SON-09）；
- 读取 Cursor 内部数据库 `state.vscdb`；
- 跟随 Grok 账号切换，或跨账号自动收集所有 bot；
- 自动读取 VibeBuddy 的钥匙串或偏好设置（PRD 禁止借用旧 App 凭据）。

## 2. 四个界面

代码现状：只有一个 `WindowGroup` 主窗口（`Sources/SonoriApp/SonoriApp.swift` 里的 `MainView`）；关掉窗口 App 就退出（`applicationShouldTerminateAfterLastWindowClosed` 返回 true）；播放只走系统声音（`PlaybackController` 的 `AVSpeechSynthesizer`）。

1. **菜单栏面板**
   - 用 SwiftUI `MenuBarExtra`，样式 `.window`。
   - 图标三种状态：安静、播报中（波形）、勿扰（月亮）。
   - 面板内容：正在播报（bot · 音色 · 语言 · 一句话）、暂停 / 跳过 / 勿扰、「最近进展」5 条（🔔 普通完成，★ 里程碑）、在线头像、「阵容… ⌘L」「设置… ⌘,」。
   - 关窗不退出：上面那个函数改成返回 false。
   - 应用形态：默认 `.accessory`，没有 Dock 图标；打开阵容或设置窗口时临时切到 `.regular`，所有窗口都关掉后切回去。`build-app.sh` 生成的 Info.plist 加 `LSUIElement=YES`。（已确认，见第 9 节）

2. **顶部胶囊浮层**
   - 屏幕顶部居中，用不抢焦点的 `NSPanel`（`.nonactivatingPanel`），4 秒后自动收起。
   - 文案示例：「图灵 · 七海：论文_17 引文核完了」；里程碑额外显示「里程碑 · 全文朗读」。
   - 默认开启，在「设置 › 通用」里可以关；勿扰时段不弹。

3. **阵容窗口（B 方案）**
   - 顶部分两个标签：「阵容」和「历史」。「历史」就是现在的收件箱列表和详情（筛选、原文、摘要、重播），挪到这里当次要页。
   - 卡片墙按部门分组。每张卡片显示：头像、昵称、英文名或来源名、来源标签（Grok Bot / Codex / Antigravity / Cursor）、音色名和语言、服务商、▶ 试听、提示音名、在线状态。
   - 正在播报的那张卡片外圈发光，并带波形。
   - 点卡片，从右侧滑出声音选择器：
     - 搜索框；标签依次为 全部 / 中文 / 日语 / 韩语 / 英语 / ★ 收藏 / 预设包；按语言分组列出，每行有试听按钮，并标「免 Key」或服务商名。
     - 未配置 Key 的服务商的音色置灰，点了直接跳到「设置 › 声音服务商」。
     - 底层复用 `VoiceCatalog.search/grouped`；现有的 `SonoriUI/VoicePicker`（下拉加搜索面板）可作参考，但要改成侧栏列表形式。
   - 预设包（如「日语女声组」）一键套给一个部门，按顺序给每个 bot 分配不同音色，同一部门内不撞声。
   - 部门数据：`AgentProfile` 新增 `department`、`avatar`、`chime`、`milestoneRule` 字段。Grok Bot 来源默认用名册里的分组；没有分组的归入「未分组」，可以拖动调整。

4. **设置窗口（仿 Grok 设置）**
   - 左侧四个标签，每页只放几行：
     - **通用：** 登录时启动（`SMAppService.mainApp`）、显示菜单栏图标、勿扰时段、自动播报总开关、顶部浮层开关、进展分级（提示音 + 里程碑朗读 / 全部朗读 / 只放提示音）。
     - **声音服务商：** 见第 3 节。
     - **摘要：** 见第 4 节。
     - **来源：** 见第 5 节。
   - 现在的 `ConnectionsView` 和 `TextServiceEditor` 拆进对应标签，不再用弹窗套弹窗。

## 3. 声音服务商与播放管线

- **列表顺序：** Edge TTS（默认兜底，不需要 Key）、MiniMax、Gemini、OpenAI、Grok、千问、豆包。
- **DeepSeek：** `VoiceProvider` 里保留，界面上隐藏（目前没有语音模型）。
- **每行内容：** 显示状态（已连接 / 未连接 / 出错）。点「连接」后展开：API Key、区域（千问分国内 / 国际，MiniMax 分中国区）、「测试」按钮。
- **Key 存放：** 钥匙串，每家一个条目，service 为 `com.sonori.agentvoice.voice.<provider>`；继续沿用现有的 `TextServiceCredentials` 写法。
- **Grok 适配器（新增 `GrokSpeechSynthesizer`）：** 已按 xAI 官方文档核实（docs.x.ai › Text to Speech，2026-10 查阅）。
  - 接口：`POST https://api.x.ai/v1/tts`，请求头 `Authorization: Bearer <key>`。
  - 请求体：`text`（单次最多 6 万字符）、`voice_id`（默认 `eve`，还有 `ara`、`rex` 等）、`language`（含 `zh`、`ja`、`ko`、`en`）。
  - 返回 MP3 原始字节；音色列表用 `GET /v1/tts/voices` 获取。所有音色都能说所有支持的语言。
  - 实现照着 `OpenAISpeechSynthesizer` 加 `SpeechSynthesisHTTP` 写。
- **接入真实播放：**
  - `PlaybackController` 改为按 `VoiceProfile.provider` 选合成器（`SpeechSynthesis.synthesizer`），队列复用 `CompletionSpeechQueue` 或 `ReadAloud`。
  - `VoiceProfile` 加 `provider`、`model` 两个字段；旧数据迁移成 `provider = system`。
  - 系统声音（AVSpeech）保留为离线兜底。
  - 兜底规则：云端失败时，只有用户在 bot 上开了「允许备用声音」才降级到 Edge TTS 或系统声音，并在历史里写明实际用了哪个声音。默认失败就是失败，不悄悄换声（PRD 原则）。
- **测试：** 一律用 stub `URLProtocol` 和内存凭据存储，不碰真实钥匙串和真实 Key。

## 4. 摘要（只在后台）

- 设置页只放：服务商下拉（DeepSeek / 千问 / OpenAI / Gemini / MiniMax / 豆包 / Grok）、模型下拉（带推荐值，可以手填）、朗读方案（里程碑读摘要 / 读原文）、朗读语言（跟随音色 / 中 / 日 / 韩 / 英）。
- 复用：Sonori 已有的 `SonoriCore/ReportTextService.swift`（OpenAI 兼容的 Chat Completions，按 `docs/PORTING.md` 从 VibeBuddy 的 `CompletionSummaryHTTP` 改写而来）。
- 服务商 → 地址 / 推荐模型的对照表，参考 VibeBuddy 的 `~/Projects/iOS-vibebuddy/VibeBuddyMac/Sources/VibeBuddyMacCore/CompletionSummaryConfiguration.swift`（`recommendedModel`）。照 MIT 许可复制，并在 `docs/port-manifest.json` 里记下来源哈希。Key 让用户自己粘贴，不从 VibeBuddy 读取。
- 「带上任务需求」：摘要请求除了回报正文，再附上该会话第一条用户消息作为「需求」，截断到 2000 字。这比现在「只发一条回报」的范围大。（已确认，见第 9 节）

## 5. 来源

- **四个来源各一个开关，另加一个「自动发现」开关。** 自动发现会扫描固定位置，列出候选会话或 bot，由用户勾选确认后才开始接收。原来的 `NSOpenPanel` 手动选择保留在「高级」里作为后备。
  - **Codex：** `~/.codex/sessions/**.jsonl`，自动跟进最新的会话文件。
  - **Antigravity：** `~/.gemini/antigravity-cli/conversations/*.db`。
  - **Grok Bot：** `~/Library/Application Support/Grok Bot/sand-client-persistence/`。现有 `BotCacheSource` 能把 `.blob` 文件名解码成 `…account.<账号>.transcript.replicas.<bot>`，并能读名册。所以可以只在当前缓存的账号范围内自动列出全部 bot，不跨账号、不跟随账号切换。
  - **Cursor（新增，只读）：** 在 Helios 上只看了目录结构，没读内容。
    - Agent 对话记录在 `~/.cursor/projects/<工作区路径改写>/agent-transcripts/<uuid>/<uuid>.jsonl`，每行一个 JSON，形如 `{role, message:{content:[…]}}`。本机目前只有 11 个文件，覆盖不全。
    - 另有 `~/.cursor/chats/<hash>/<uuid>/store.db + meta.json`，以及 IDE 的 `~/Library/Application Support/Cursor/User/globalStorage/state.vscdb`（约 410MB，内部格式），这两处都不碰。
    - 更可靠的信号是 Cursor 官方 hooks 里的 `stop` 事件（`~/.cursor/hooks.json`，用户机器上已有这个文件）。但这要改用户的配置。
    - v1 先只读 transcripts：一轮结束的判断 = 最后一条是 assistant 消息，且文件 30 秒没有再变化。v1 不做 hooks 方式。（已确认，见第 9 节）
- **身份规则：** 每个来源的会话或 bot 都有稳定 ID。昵称、部门、声音绑定在这个 ID 上（沿用 SON-02）。首次接入和离线补收照旧静默。

## 6. 进展两档

- **普通完成：** 播这个 bot 的短提示音（0.3–0.8 秒）。App 内置约 10 种（钟、木鱼、水滴、风铃、三角铁……），同一部门自动错开；可选再读一句标题（默认关）。
- **里程碑：** 用这个 bot 的音色完整朗读（或读摘要，按第 4 节设置）。
- **v1 怎么判断是里程碑（最简单的做法）：** 满足下面任一条就算。
  1. 回报文字里有 `★`、`[里程碑]` 或 `milestone`（不区分大小写）；
  2. 这个 bot 的「每次都全文朗读」开关打开了。
  
  每个 bot 可以再加自定义关键词。不做模型判断。（已确认，见第 9 节）

## 7. 韩语

- `VoiceLanguage` 加 `.korean = "ko"`（bcp47 写 `ko-KR`），`ReadingLanguage` 加 `.ko`（显示为「韩语」）。
- 音色目录补上 Edge TTS 的 `ko-KR-SunHiNeural`（선히 · 女）和 `ko-KR-InJoonNeural`（인준 · 男），上线前要实际试听确认。Grok 的音色支持 `ko`，也要在目录里出现。
- 摘要提示词和试听文本加上韩语版本。

## 8. 分期交付

- **前置：** 仓库现在**没有远端**（`git remote -v` 为空）。当前分支是 `codex/native-app-loop`，`main` 只有初始提交，工作区里还有未提交的 Edge TTS 相关改动。
  1. 用户先在 GitHub 建私有仓库；
  2. 把当前分支整理成 PR 并 squash 进 main；
  3. 之后每个里程碑一个 PR，只用 squash 合并，禁止 force push；
  4. 测试不读真实凭据，不调用真实服务；真实服务的验收单独记在 `docs/qa/`。
- **各里程碑：**

| PR | 内容 | 验收标准 |
|---|---|---|
| M1 外壳 | MenuBarExtra 面板、三态图标、关窗不退出、无 Dock 图标策略、顶部胶囊浮层、阵容和设置窗口空壳、快捷键 ⌘L / ⌘, | 关掉所有窗口后图标还在；播报时图标是波形、勿扰时是月亮；浮层不抢焦点；现有测试全部通过 |
| M2 阵容 | 部门卡片墙、新增 Profile 字段及迁移、发光状态、右侧声音选择器（搜索 / 分组 / 收藏 / 预设包）、历史标签（迁移现有收件箱） | 旧版 `inbox-v1.json` 能无损迁移；两个同名 bot 的声音互不串；套用预设包后同部门不撞声 |
| M3 播放与服务商 | 每家服务商一个钥匙串条目、「声音服务商」设置页、PlaybackController 接入 SonoriAudio、Edge TTS 兜底、系统声音离线兜底、隐藏 DeepSeek | 不配任何 Key 时 Edge TTS 能播（真机试听记录）；某家失败时明确报错，没开备用就不换声；stub 测试覆盖各家 |
| M4 Grok + 韩语 | GrokSpeechSynthesizer、音色列表、`ko` 语言、Edge 韩语音色 | stub 测试覆盖请求格式和错误分级；真机各听一条 Grok 和一条韩语（记录在 qa） |
| M5 来源 | 自动发现（Codex / AG / Grok Bot）、Cursor 只读适配器、「来源」设置页、手动后备 | 每个来源用真实数据接入一次并记录；首次接入静默；断开后不再读取 |
| M6 两档与摘要 | 提示音库、里程碑规则、「摘要」设置页、需求上下文 | 普通完成只响提示音；带 ★ 的回报完整朗读；摘要失败时回退原文并注明 |

## 9. 已确认（2026-10-12，用户全部采纳推荐答案）

1. **里程碑标记：** 回报文字含 `★` / `[里程碑]` / `milestone` 关键词（不区分大小写），或该 bot 打开了「每次全文朗读」开关，就算里程碑。
2. **应用形态：** 只常驻菜单栏，没有 Dock 图标（`.accessory` + `LSUIElement=YES`）；打开阵容或设置窗口时临时出现，窗口全关后隐藏。
3. **Cursor 来源：** v1 只读 `~/.cursor/projects/*/agent-transcripts/` 下的对话记录，不改 `~/.cursor/hooks.json`。
4. **摘要范围：** 摘要请求附上该会话第一条用户消息作为「需求」（截断到 2000 字）。
5. **GitHub 仓库：** 私有仓库 `semantic-craft/sonori`；当前未提交的 Edge TTS 改动并入第一个 PR（#1）。
