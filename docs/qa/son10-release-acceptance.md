# SON-10 多来源、多音色发布验收矩阵

> 本文记录历史版本的证据；当前进度只见 [HANDOFF](../HANDOFF.md)。新冒烟使用 `sonori-m1-smoke-<PID>.json` 和 `passed/failed/skipped` 三态；重放与判定见 [本轮 QA](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/review-fixes-20261012.md)，旧布尔值/数量不能作为新版本验收标准。

2026-10-12，关联 [issue #9](https://github.com/semantic-craft/sonori/issues/9)。**工程复验通过；真实发布验收尚未全部通过。** 本批交付矩阵、可重放证据及一个验收测试修补，待用户项目不勾选。商标和公开发布不在范围内。

## 受验版本与范围

- 独立 clone `.worktrees/son10-release-acceptance`，分支 `codex/ui-v1-son10-release-acceptance`；开工 fetch 后从 `acce4b9` rebase 到 `db3265e5c4039070fb31be1ca65227673cfff4e2`（含 PR #22/#23/#24）。产品 Sources、资源与脚本没有修改，只有测试 fixture 与文档增量。
- macOS 27.0.1（26A434）、arm64、Apple Swift 6.4。本轮源码及测试身份见 [SHA-256](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/source-sha256.txt)，打包二进制见 [SHA-256](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/artifact-sha256.txt)。后续文档提交不改变这些受验内容。
- 全部命令在当前 clone 的非 login shell 执行，没有加载开发凭据。没有读取真实钥匙串、调用收费服务、发送或 ack 消息、更改来源/VibeBuddy/Yobiru 配置；没有读取真实 Codex/Cursor 数据，也未扫描其目录。
- 本轮全部新增来源输入为临时 fixture；历史真实证据仅从仓库读取。历史证据的版本、时间和覆盖边界保留，不当作当前 M5 接入界面重验。
- 不安装、不操作 `~/Applications/Sonori.app`、登录项或注销桌面；[PR #24](https://github.com/semantic-craft/sonori/pull/24) 的记录直接引用。没有动主工作区或其他 clone。

状态定义：「已验证」仅适用于同一行列明的范围；「未验证／待用户／待真机」表示该项仍未通过。fixture、原生播放回调、AX 树和用户听音分别计证。

## issue #9 验收标准

- [ ] 四来源各一份真实接入证据：Grok Bot、Codex 有历史实时证据，AG 只有历史终态；Cursor 无真实证据；M5 当前接入流程仍待真机。
- [ ] 至少两个 bot 的不同专属音色经用户实际听过并确认：本轮三条模拟回报、两个系统音色实际播放通过；用户听音未确认。
- [ ] 重启、断网、补收不误播；VoiceOver 标签可辨：重启/恢复、来源失联/补收自动化通过，AX 标签已观察；物理断网恢复及完整 VoiceOver 操作待用户。
- [x] 商标和公开分发另行决定：本批未做，未公开发布。

## 逐来源矩阵

| 来源 | 已验证及证据 | 未验证 / 下一步 |
|---|---|---|
| Grok Bot | **历史真实实时入箱与播放已验证**：原生 `t760s2938`、`t760s2939`，各一份、正文哈希匹配、Tingting played；[JSON](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/logs/bot-live-delivery.json)。历史 122 条重读/重启零重复、源字节不变：[日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/logs/bot-real-retry.txt)。本轮 `MultiSourceAcceptanceTests` 验证模拟新回报、重送、静默补收与语音；[全量日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/tests.log)、[原生音频](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/native-audio.log)。 | **未验证／待真机**：当前 M5 候选选择/账号固定流程的真实新回报、人耳确认。历史只证明当时选定缓存，不代表云端完整历史或所有账号。 |
| Codex | **历史真实实时回报已验证**：2026-10-12 05:48 +08:00，原生事件 `01a12cd9-ffb5-7203-a64a-32fe338e4fa6`，正文哈希匹配、单份、Reed played、未读保留；[JSON](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/logs/codex-live-receipt.json)、[历史说明及内容指纹](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/source-app-continuation.md)。本轮 `SourceMonitorTests.testLiveAppendRetryAndOfflineRecovery` 覆盖静默首收、新回报、重启、文件失联与睡眠恢复。 | **未验证／待真机**：当前 M5 真实发现/文件轮换的端到端接入、人耳确认。本轮没有访问真实 `~/.codex`。 |
| Antigravity CLI | **历史真实读取已验证**：1 条原生终态且 idle，2026-10-12 05:42 的 [opt-in 日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/logs/antigravity-real-source.txt)；历史原生窗口静默接入见 [说明](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/source-app-continuation.md)。本轮临时 SQLite+全文经实际 AppModel 轮询、播报及恢复通过。 | **未验证／待真机**：真实新终态实时回报与播报、当前 M5 接入路径。桌面版来源协议不在本批实现范围。 |
| Cursor | **仅 fixture 已验证**：`CursorSourceTests`、`SourceSettingsTests.testCursorInitialUnsettledCompletionIsSilentAndLaterCompletionIsLive`、`testUnchangedCursorUserTailSkipsBodyUntilRevisionOrSettlingDeadline`，见 [本轮日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/tests.log)。 | **真实接入未验证／待用户**：没有真实证据，不记通过。本轮不读 `~/.cursor`；由用户在 Sonori 选择会话并等待 assistant 尾部稳定 30 秒，记录初次静默及后续新回报。 |
| Yobiru（可选，含原 SON-05） | **历史真实 receipt 读取已验证**：6 条已有认证收件，原生接入后静默；[日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/logs/yobiru-real-receipts.txt)、[历史矩阵](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/yobiru-source-acceptance.md)。本轮模拟 receipt 的入箱、重复、重启、离线补收及系统语音通过。 | **真实新跨机投递未验证／待真机**：本轮未发送、未 ack、未修改 receiver；既有 receipt 不是新跨机闭环。等待用户正常通信自然到达后，只读核对身份、原生 ID、策略与播放。 |

## 端到端与此前待真机项

| 项目 | 状态 | 证据与验收边界 |
|---|---|---|
| 至少两个 bot 使用不同专属音色 | **原生自动化已验证；用户听音待用户** | PID **39518**，三个模拟来源（三条回报），Tingting（zh-CN）和 Albert（en-US）两个实际 voice ID；队列清空、played=3、未读保留、声音与各身份档案一致。[日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/native-audio.log)。没有云端服务；不将 didFinish 或 actualVoice 当作用户确认。 |
| 重启后队列暂停、手动继续 | **持久层及原生恢复已验证** | 本轮 `runLoop` 重建 InboxStore/AppModel 后保留 3 条队列并断言 paused，再显式继续至三条播完；不是本轮两个 App 进程间重启。历史已安装 App 跨进程证据：[4 个 job IDs/音色快照保持、暂停与 2 条补收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/logs/yobiru-installed-recovery.json)，关联 [历史说明](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/yobiru-source-acceptance.md)。本轮未重启已安装 App。 |
| 来源失联、离线补收不误播 | **fixture 已验证** | `SourceMonitorTests` 模拟来源消失、恢复、60 秒轮询间隔，补收不加队列；多来源重建后另增三条静默，音频运行最终 reports=9、pending=0。不是关闭真实网络。 |
| 云端失败不擅自换声 | **stub 已验证；物理断网待用户** | `CloudPlaybackTests.testNoFallbackOnFailureAndNoSystemSpeech` 及显式备用测试均通过；未切断本机网络、未对真实语音服务做断网/恢复。真实来源上游未落盘记录的补收仍受缓存保留限制。 |
| VoiceOver 标签可辨 | **AX 部分已验证；完整读屏未通过** | 10-18 已实际启用 VoiceOver 并恢复 off；工具未取得可确认的读屏光标/朗读和激活结果，不能据此勾选。历史 AX 证据保留，见[最新接续与边界](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/review-keyboard-20261018/README.md)。 |
| 纯键盘历史与主入口 | **本轮隔离界面主路径通过；全控件未验完** | 同路径修复前输入落在阵容，修复后 ⇧⌘H 聚焦历史搜索，输入/清空/Tab/方向键查看正文/Esc 通过；阵容检查器与 ⌘, 设置入口重走。完整 VoiceOver、胶囊/Space 及全部设置/播放操作不随此勾选，见[记录](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/review-keyboard-20261018/manual-keyboard.json)。 |
| M4 Grok 真实试听 | **未验证／待用户** | [M4](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/ui-v1-m4.md)记录当时 Sonori Key 不存在、未调用；本轮不重新检查或读取 Key，不据旧结果推断当前配置。用户自行在 Sonori 配置后再试听。 |
| M4 韩语人耳试听 | **待用户** | 历史 SunHi 固定文本实际播放：[JSON](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/evidence/ui-v1-m4-korean.json)。该结果早于侧栏 preview 修复，不代替修复后 SunHi/InJoon/Grok 韩语试听；本轮韩语 preview stub 回归通过，人耳未确认。 |
| M5 四来源真实接入与 AG 实时回报 | **未完成／待真机** | 逐来源边界见上表及 [M5](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/ui-v1-m5.md)；历史真实日志不填平 M5 的新流程缺口。 |
| M6 真实模型摘要质量与听感 | **未做／待用户** | [M6](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/ui-v1-m6.md)、[summary-language](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/summary-language.md)。本轮 ReportText/ReadingPlayback stub 验证失败回退、语言冲突、快照/取消；未调用真实模型，不评价事实忠实度、译文质量或音质。旧 summary-language 的“只发回报”描述是历史，M6 已增加有界首条需求。 |
| SON-09 全新 macOS 账号安装到第一条真实回报 | **未做／待用户** | [SON-09](son09-onboarding-distribution.md)的隔离引导演练只用样例，不能代替全新账号、登录或真实回报。 |
| Applications 安装与启动 | **历史已验证，本轮不重做** | [PR #24](https://github.com/semantic-craft/sonori/pull/24)：0.2.0 (2) arm64，源提交 `7462087`，安装于 `~/Applications/Sonori.app`；[结构化记录](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/installed-login-item.json)含二进制哈希。 |
| 真实登录项启用→重开→关闭→再启用→关闭并退出→重开 | **历史已验证，本轮不重做** | 同一记录的 PID **96063 / 96961 / 97592**，真实 SMAppService 回读成功，最终关闭。未遇到系统批准提示，因此批准提示交互不算已验。 |
| 注销后自动启动 | **待用户，按用户选择稍后做** | PR #24 明确未测；不代理注销桌面，不改变当前登录项。 |
| 升级 | **App 替换已验证；跨版本真实数据迁移待用户** | PR #24 已从旧 build 1 替换为 build 2、保留旧包；日常收件箱仅核对大小/mtime 未变，未读取内容，不能推断档案/队列迁移通过。本轮旧格式迁移 fixture 测试通过。 |
| 卸载 | **关闭登录项并退出已验证；实际移除未做／待用户** | PR #24 未移除最终 App；不重复卸载。实际移除/重装及保留数据体验按 [INSTALL](../INSTALL.md)由用户择时验收。 |
| Developer ID、公证、Gatekeeper | **未做／待用户** | 历史 SON-09 release 门禁拒绝 ad-hoc 包仅是门禁证据。本轮仅 ad-hoc 严格签名校验，不宣称 Developer ID、公证或下载隔离属性通过；公开发布另行决定。 |
| Intel 构建与运行 | **未做／待真机** | 本轮只构建 arm64，未安装交叉工具链或测试 Intel/Rosetta。 |

## 本轮执行证据与小修补

| 命令 / 检查 | 结果 |
|---|---|
| `swift build` | exit 0，[日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/build.log) |
| `swift test`（修补后完整运行） | exit 0；129 XCTest（8 个原有 opt-in 跳过），46 Swift Testing 全通过；[日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/tests.log)。没有新增跳过或放宽原有断言。 |
| `bash scripts/build-app.sh` | exit 0，release arm64 + ad-hoc + strict codesign；[日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/package.log)。仅当前 clone 的 dist，不安装。 |
| `SONORI_SYNTHETIC_AUDIO=1 swift test --skip-build --filter MultiSourceAcceptanceTests.testSyntheticSourcesNativeSpeech` | 修补前 exit 1，3 条 actualVoice=nil 断言失败：[原始日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/native-audio-before.log)。修补后 exit 0，1 项通过、两个真实系统音色、PID 39518：[日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/native-audio.log)。 |
| `open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview` | exit 0，PID 38865，47/47 全 true；[结果](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/native-smoke.json)、[启动/命令/PID/新鲜度/退出核对](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son10-evidence/launch.json)。使用内存凭据与临时收件箱/来源根目录，验收进程已退出。 |

发现的是**验收 fixture 过期**：M6 普通完成默认播提示音，旧多来源音频测试没有要求全文朗读，导致只完成 cue，actualVoice=nil；XCTest 失败后旧日志仍打印固定 PASS。修补仅给这些模拟档案设置 `alwaysRead`，在默认测试也断言入队为 milestone，原生测试要求两个实际 voice ID；输出改为实际观测值，最终成功与否以 XCTest/退出码判断。产品行为未改动，普通完成提示音测试仍保留。

重放顺序：先 `swift build`、`swift test`，再上述 opt-in 原生语音命令；需要原生窗口时打包并使用两个隔离参数。语音命令会发出本地样例声音，无需 Key、无需改来源；必须由用户另行确认听感。固定系统临时 smoke JSON 会被后续运行覆盖，应按 PID 与启动时间取证。

没有发现需要扩大本票实现范围的产品缺陷；PR 无新产品缺陷 issue 草稿。未完成项目是上表的验收缺口，仍阻止将 #9 宣称全部通过。PR 保留 `Closes #9`（按本次要求），以草稿提交且不合并；人工合并前须补齐或由用户明确接受剩余验收安排。

## 交接与取舍

UX：复用已有安装/登录项结果，避免打断日常环境；真实听感、首次使用与注销体验留给用户确认。DX：使用现有 fixture、原生测试和哈希，修复会误导结论的验收输出，不添加依赖或发布工程。AX：保存实际可访问性标签和截图供复核，同时保留 VoiceOver 听觉导航缺口；后续 agent 可沿本矩阵直接补证据，无需重做历史安装。
