# Sonori 完整产品审查

- 仓库：`semantic-craft/sonori`
- 提交：`5eb54ce31c7824986526edfc1f2c842e6f2f70a9`（`SON-10：汇总多来源多音色验收证据与待真机矩阵 (#25)`，与 `origin/main` 一致）
- 方式：只读。未改源代码，未跑构建或测试，未提交或推送。
- 日期：2026-10-12
- 范围：`Sources/`、`Tests/`、`Package.swift`、`scripts/build-app.sh`、`AGENTS.md`、`README.md`、`docs/STATUS.md`、`docs/DECISIONS.md`、`docs/planning/backlog/voice-app/SPEC-ui-v1.md`，以及开放 issue [#16](https://github.com/semantic-craft/sonori/issues/16)、[#9](https://github.com/semantic-craft/sonori/issues/9)。

优先级含义：

- **P0**：可直接造成凭据离开 Sonori 钥匙串边界、写入用户来源数据，或核心数据在无提示下损坏。
- **P1**：已证实的错误行为、隐私披露不足，或会让验收结果失真。应先于下一批功能改动处理。
- **P2**：可维护性、规格漂移、加固和体验余量。

本轮没有 P0。钥匙串写入使用 `kSecAttrAccessibleWhenUnlockedThisDeviceOnly`，隔离冒烟改走内存凭据，来源错误进统一日志时标记了 `privacy: .private`，Edge SSML 有转义，Antigravity 先把数据库复制到临时目录再打开。这些设计是对的，下面不把它们算成问题。

## P1

### 1. 摘要服务的 Key 关不掉，改地址或模型时「留空保留」会失败

- 位置：`Sources/SonoriApp/TextServiceEditor.swift:29`、`Sources/SonoriApp/TextServiceEditor.swift:40`、`Sources/SonoriApp/TextServiceEditor.swift:67`、`Sources/SonoriApp/TextServiceCredentials.swift:11`
- 问题：安全输入框写着「留空保留现有凭据」。保存时如果地址或模型变了，会换成新的 `UUID`，再按新 id 读钥匙串。旧 Key 在旧 id 下，读不到，于是抛出「缺少凭据」。用户必须重新粘贴 Key。点「关闭服务」只把 `textService` 置空，没有 `SecItemDelete`。声音服务商的「断开并删除 Key」会删掉自己的条目，摘要服务没有对等操作。钥匙串里因此留下 Sonori 专用 Key，应用界面已经显示服务关闭。`Tests/` 里没有覆盖这条保存和关闭路径。
- 建议：地址或模型变化时，把旧 id 的 Key 迁到新 id，或明确要求重新输入并在成功后删除旧条目。「关闭服务」和更换服务商时删除对应 `com.sonori.agentvoice.text-service` 条目。补一个内存钥匙串假的单测：留空迁移成功、关闭后 `read` 为空。

### 2. Codex 一条坏的完成记录会丢掉整次读取，并让下一轮新回报静默

- 位置：`Sources/SonoriCore/CodexSource.swift:59`、`Sources/SonoriApp/AppModel.swift:303`
- 问题：解析到 `task_complete` 时，身份、回合、时间和正文任一不满足就抛 `invalidCompletion`，函数直接失败，同一次已经解析出的更早回报也不会入库。`poll` 的 `catch` 会 `clearBaseline`。文件随后又可读时，`historical` 变为真，新回报按离线补收处理，不自动入队。一次半截写入或一条异常事件，会让这个会话从「已连接、会播新回报」变成「失败，恢复后静默」。
- 建议：跳过无法证明完成的单条事件，继续后面的行；只有会话身份变化才整批失败。已经成功收过的文件，不要因为一次解析失败就清掉基线。为「坏行夹在两条有效 `task_complete` 之间」加 fixture 测试，断言有效条入库且基线还在。

### 3. 播放结果写盘失败后，本次进程的播放循环停住

- 位置：`Sources/SonoriApp/PlaybackController.swift:247`
- 问题：`finish` 在 `store.finish` 抛错时只把状态文案改成「播放结果无法保存；请检查磁盘，重启后可手动恢复」。`current`、`cloudActive` 和云端队列都保持原样。之后 `pump` 看到 `current != nil && cloudActive` 就返回。磁盘恢复后，界面没有重试，新的回报也不会再开播，直到进程重启。重启路径本身会把中断的 `playing` 改回 `queued` 并暂停，所以数据还在，坏的是这一轮进程。
- 建议：`catch` 里照样 `cancelCloud()`、清掉 `current` / `preparation`，并把该条标成失败或留在队列里可重试。状态文案保留。加一个让 `store.finish` 失败的测试，断言随后还能 `pump` 下一条。

### 4. issue #16 的两项冒烟检查仍会在 Bot 环境下记成失败

- 位置：`Sources/SonoriApp/ShellSmokeAcceptance.swift:31`、`Sources/SonoriApp/ShellSmokeAcceptance.swift:75`、`Sources/SonoriApp/ShellSmokeAcceptance.swift:97`、`Sources/SonoriApp/ShellSmokeAcceptance.swift:166`
- 问题：[#16](https://github.com/semantic-craft/sonori/issues/16) 仍开放，没有评论。issue 记录在 `6f682fe` 上，从 Bot shell 启动时 `capsuleObservedActiveShellKey`、`pauseShortcutChangesState` 失败；交互式 Codex 会话里同一构建是 34/34。当前 `main` 仍把这两项写成布尔值：前者要求 `NSApp.keyWindow` 已经是阵容或设置窗口，后者用 `NSApp.postEvent` 投递 ⇧⌘Space，再等播放状态变化。窗口激活被系统拒绝、或进程不在前台时，等待超时后记 `false`。同一机制还有 `searchShortcutFocusesText`（⌘F 必须看到文本 `firstResponder`），M5 验收里曾经失败过。JSON 只有 `checks: [String: Bool]`，没有「环境不满足、跳过」这一档。结果写到固定路径 `$TMPDIR/sonori-m1-smoke.json`，并行冒烟会互相覆盖；`AGENTS.md` 已经提醒核对 `processID`，代码没有把这次运行与文件名隔开。
- 建议：投递快捷键前记录前台进程和 `keyWindow`。应用没有成为前台、或事件没进本进程队列时，把该检查写成 `skipped` 并带原因，不要写成 `false`。产品时序问题才保持失败，并可在 10 秒预算内重试一次。冒烟文件名带上 `processID`。用「非前台启动」和「已前台启动」各留一份 JSON，关 #16 前在 SON-10 里再跑一轮。

### 5. Edge「免 Key」会把整段朗读文本送到微软的非官方端点，声音页没有发送确认

- 位置：`Sources/SonoriApp/VoiceProviderSettingsView.swift:36`、`Sources/SonoriApp/LineupCatalog.swift:73`、`Sources/SonoriApp/PlaybackController.swift:153`、`Sources/SonoriAudio/EdgeTTSSpeechSynthesizer.swift:71`、`Sources/SonoriAudio/EdgeTTSSignature.swift:10`
- 问题：系统声音是默认路径。用户一旦选了 Edge 音色，云端朗读发送的是「昵称 + 回报正文或摘要」，不是连接测试那句固定文案。状态文案是「免 Key · 待测试」，目录名是「微软 Edge TTS」。摘要页有「保存服务并允许发送」，Edge 没有对等的一句说明：文本会离开这台 Mac。签名材料写死在 `EdgeTTSSignature.swift` 第 12 行附近，请求打到 `dev.microsofttranslator.com` 换区域令牌，再把 SSML 发到对应的 `tts.speech.microsoft.com`。这是公开客户端材料，不是用户 Key；本报告不抄录其内容。微软可以随时让这条非官方路径失效，应用会把失败显示成普通语音错误。
- 建议：在声音服务商的 Edge 行和第一次选用 Edge 音色时写明「朗读文本会发送到微软服务，不经 Sonori 账号」。令牌只留在内存这一条可以保持。在 `docs/STATUS.md` 的验收边界加上「Edge 依赖非官方端点，可能整段失效」。不要把签名材料写进日志、验收记录或新的文档。

### 6. 顶部胶囊把回报正文铺到所有 Space，而且点不掉

- 位置：`Sources/SonoriApp/AppModel.swift:53`、`Sources/SonoriApp/MenuBarShell.swift:248`、`Sources/SonoriApp/MenuBarShell.swift:263`
- 问题：规格里的胶囊示例是一句短文案。实现传入 `preparedText ?? job.text`，视图最多两行，面板 `level = .floating`，`collectionBehavior` 含 `canJoinAllSpaces` 和 `fullScreenAuxiliary`，`ignoresMouseEvents = true`。回报开头经常是命令、路径或密钥。这段文字会出现在全屏空间和其他 Space 上，鼠标点不掉，只能等约 4 秒或开勿扰。通用设置里可以关掉浮层，默认是开的。
- 建议：胶囊只显示昵称、音色和一行标题（`Report.title` 已有 90 字截断）。正文留在菜单栏面板和历史详情。去掉 `ignoresMouseEvents`，或提供不抢焦点的关闭。全屏时默认不加入 `fullScreenAuxiliary`，除非用户打开「在全屏上显示」。

## P2

### 1. 收件箱只增不减，每次变更都在主线程重写整个 JSON

- 位置：`Sources/SonoriCore/InboxStore.swift:37`、`Sources/SonoriCore/InboxStore.swift:69`
- 问题：每条回报保存全文。`update` 在主线程编码整份快照再原子替换。播放状态、已读、轮询入库都会走这里。队列超过 10 条时，自动回报仍入库但不入队，也没有单独提示；手动入队才会抛 `queueFull`。文档写了这个上限，界面只说「收到 N 条新回报」。
- 建议：快照编码挪出主线程，主线程只替换已写好的结果。给历史加保留上限或导出。自动入队被上限挡住时，在菜单栏状态写「有回报未入队」。

### 2. 测试网没有门禁，几处时序和产品路径没有回归

- 位置：`Tests/SonoriAppTests/MenuBarShellTests.swift:31`、`Tests/SonoriAppTests/CloudPlaybackTests.swift:107`、`Tests/SonoriCoreTests/CodexSourceTests.swift`（无坏行夹在有效完成记录之间的用例）、`Package.swift:1`
- 问题：仓库没有 CI 配置，也没有把 `swift test` 收成提交前必跑的脚本。`AGENTS.md` 要求本地测试，门禁靠人。`MenuBarShellTests` 和 `CloudPlaybackTests` 用固定睡眠等播放，负载高时会抖。默认套件里 8 个 `XCTSkip` 是真实来源和出声验收，跳过是对的；它们对应仍开放的 [#9](https://github.com/semantic-craft/sonori/issues/9)，不能当成已经听过或已经接过真实会话。摘要 Key 的轮换、关闭删除、Codex 坏行，都没有测试。
- 建议：加一个只调用 `swift test` 的本地脚本，并在 `AGENTS.md` 写明合并前要跑它。把睡眠断言改成条件等待，上限与冒烟的 `waitUntil` 一样。不要为了门禁去加 GitHub-hosted runner，除非仓库明确要公开 CI。

### 3. 应用用不到的第二套界面，以及未引用的资源

- 位置：`Sources/SonoriUI/VoicePicker.swift:8`、`Sources/SonoriUI/ReadAloud.swift:6`、`Package.swift:15`、`Sources/SonoriAudio/SpeechSynthesis.swift:165`、`Resources/SonoriLogo.svg`、`Resources/manga/`
- 问题：`VoicePicker` 没有任何调用。`ReadAloud` 只被 `Tests/SonoriUITests/PlaybackIntegrationTests.swift` 使用。`SonoriApp` 目标依赖 `SonoriUI`，应用源码没有 `import SonoriUI`；真正的播放在 `PlaybackController`。`VoiceStyle` / persona 只留在音频库，`VoiceServices.synthesize` 构造配置时不传 style，界面没有风格选项。`SpeechSynthesisFailure.quotaExceeded` 和英文 `message` 不是应用展示路径；HTTP 层把 402 和其他非 401/403/429 状态收成 `transport`。`scripts/build-app.sh` 只复制 `AppIcon.icns`。`Resources/manga/` 和 `Resources/SonoriLogo.svg` 在 Swift、脚本和文档里都没有引用。`prototype/` 已由 `AGENTS.md` 标明不是实现，保留即可。
- 建议：确认 `SonoriUI` 不再作为对外库之后，从应用目标去掉依赖，删除或收进明确的 legacy 目录。风格要么接到声音侧栏，要么从应用配置类型里拿掉，避免下一轮代理把它当成已上线功能。额度不足要映射到已有的 `quotaExceeded` 文案。未引用的 manga 和 SVG 移出应用资源目录。

### 4. 规格和冒烟文件会把下一个代理带偏

- 位置：`docs/planning/backlog/voice-app/SPEC-ui-v1.md:20`、`docs/planning/backlog/voice-app/SPEC-ui-v1.md:47`、`Sources/SonoriApp/SourceSettingsView.swift:85`、`Sources/SonoriApp/ShellSmokeAcceptance.swift:156`、`AGENTS.md:52`
- 问题：`AGENTS.md`、`STATUS.md` 和决策台账足够让人接着做，目录地图也清楚。规格第 2 节的「代码现状」仍写着单一主窗口、关窗退出、只有系统声音。这和 `5eb54ce` 的菜单栏应用相反。`AGENTS.md` 说这段是快照，规格正文自己没有作废标记。规格要求通用页有三档进展分级（提示音加里程碑、全部朗读、只放提示音）。现在只有每个智能体的「每次全文朗读」和关键词，没有全局「只放提示音」。冒烟结果固定文件名，并行代理会读到别人的 JSON。
- 建议：在规格顶部加一行「实现进度以 `docs/STATUS.md` 为准，第 2 节代码现状作废」。把三档分级补进通用设置，或在 `DECISIONS.md` 记一笔已改为按智能体配置、明确不做全局静音档。冒烟输出改成带 pid 的文件名。

### 5. 来源读取和文本服务 URL 还有一截边界

- 位置：`Sources/SonoriCore/CodexSource.swift:18`、`Sources/SonoriCore/CursorSource.swift:14`、`Sources/SonoriCore/ReadingSettings.swift:25`、`Sources/SonoriApp/SonoriApp.swift:20`
- 问题：Cursor 读取会拒绝符号链接，并检查 `agent-transcripts/<uuid>/<uuid>.jsonl` 形状。Codex 的 `FileHandle(forReadingFrom:)` 跟随符号链接，轮询已保存路径时也不再核对。用户来源文件若被换成指向另一份 JSONL 的链接，内容会按 Codex 回合解析。文本服务 `validatedURL()` 要求 HTTPS、禁止用户名、密码、query 和 fragment，不拒绝 localhost、链路本地和私网地址。请求不跟随重定向，这一点是对的。启动失败文案插值了 `\(error)`，Cocoa 读文件错误会带上收件箱路径，并显示在菜单栏面板里。
- 建议：Codex 与 Antigravity、Bot 一样，打开前要求普通文件且不是符号链接。文本服务保存前提示主机是否为私网或本机；产品若只允许公网，就在 `validatedURL()` 拒绝这些主机。启动失败只显示固定句子和错误类别，路径留在隐私日志。

### 6. 界面对照 HIG 还有几处可调，不挡主路径

- 位置：`Sources/SonoriApp/SourceSettingsView.swift:61`、`Sources/SonoriApp/OnboardingView.swift:56`、`Sources/SonoriApp/MenuBarShell.swift:186`、`Sources/SonoriApp/MenuBarShell.swift:140`、`Sources/SonoriApp/OnboardingView.swift:90`、`Sources/SonoriAudio/ChunkedSpeechSynthesizer.swift:14`
- 问题：
  - 「断开」立即删掉连接，没有确认，也没有撤销。HIG 对难撤销操作要求确认或可撤销。
  - 引导第 2 步在 `preview` 返回后就允许勾选「我已听到所选声音」，不等播放结束或失败。
  - 菜单栏里来源状态是同形的绿点或灰点。VoiceOver 有「来源已连接 / 未连接」，视觉上主要靠颜色。阵容卡片旁边另有文字，卡片本身是够的。
  - 设置窗口固定 700×560，引导窗口固定 720×620，冒烟还断言设置窗口的缩放按钮禁用。更大的辅助功能字号下，通用页和引导第 1 步的来源表容易挤出窗口。
  - 云端合成单请求上限约 180 字，整段上限 12000 字。播放前只检查正文不超过 11800，再拼上昵称。超限时用户看到的是「请检查 Key、模型和音色配置」。
- 建议：断开改为确认，或提供一次撤销。引导在试听状态变成结束或失败后再打开确认。菜单栏头像用形状或文字区分连接，不要只换颜色。设置和引导允许纵向拉高，并让来源列表在剩余高度里滚动。昵称加正文超过分块上限时，用单独的长度错误，不要归到 Key。

## 统计

| 优先级 | 数量 |
|---|---|
| P0 | 0 |
| P1 | 6 |
| P2 | 6 |
| 合计 | 12 |

建议的处理顺序：先修摘要 Key 的删除和迁移（P1-1），再修 Codex 坏行与播放写盘失败（P1-2、P1-3），然后按 issue #16 把冒烟的环境失败从 `false` 里分开（P1-4）。Edge 披露和胶囊正文（P1-5、P1-6）可以跟下一次界面改动一起做。
