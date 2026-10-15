2026-10-15 **图标／音频更新后真实补验通过**：日常 0.4.1 (5)，PID 64200，按安装二进制哈希定位；ZCode 登录优先额度 21:32 刷新成功（当时 5 小时 99%、周 74%），ZCode 原生客户端与 DSH headless 新回报均正文 played，实际声音 Tingting / Aoede 中文。声音、朗读和平台配置前后一致，用户继续播放后已恢复原暂停状态。满幅 ICNS 一致、包含 AudioExecution；本轮未复测重启、手动 Key 或人耳听感。[证据与完整边界](qa/zcode-deepseek-20261015/README.md#2026-10-15--图标与音频更新后的真实补验)。

2026-10-15 **PR #122 合并前复审通过**：规范／需求均无发现，保留 #121 音色目录和双方文档；集成测试 368 通过/10 跳过，隔离 46/46，真实只读扫描 0 unsupported。用户授权 squash 合并，本轮不重新安装。见 [复审证据](qa/antigravity-terminal-reasons-20261015.md#pr-122-合并前复审--2026-10-15)。

2026-10-15 **Antigravity unsupported 修复并安装验收**：补齐已知终态 7–10，非完成终态正常接入但不生成回报；真实 10 个失败消失，独立 CLI 两轮答复自动入箱且正文一致，配置与数据保留。全量 363 通过/10 跳过，见 [证据与边界](qa/antigravity-terminal-reasons-20261015.md)。

2026-10-15 **#115 统一音色目录，PR #121**：VoiceDirectory 集中快照、系统变化／前台失效与保存前复核；实现 `6cb4437`，同步 #114 后集成 `42bdee2` 为 367 通过／9 跳过，最终隔离 PID 37725 为 47 通过／1 跳过。平台菜单再次选择／重开通过；侧栏和引导实际选择证据保留。未安装，未验真实系统音色安装／移除。见 [QA](qa/voice-directory-115/README.md)。

2026-10-15 **PR #120 复审通过，授权合并、不安装**：两轴无新增阻断发现；补暂停门闩取消回归和原生静音播放器完成回调验收。全量 362 通过/9 跳过，显式原生音频 1/1，隔离原生 PID 92841 为 46/46。见 [复审证据](qa/audio-lifecycle-114/README.md#pr-120-合并前复审2026-10-15)。

2026-10-15 **#114 音频执行生命周期**：提示音、云端正文和试听共用事件驱动 AudioExecution，集中暂停/恢复/取消/完成，保持备用与保存边界。全量 361 通过/8 跳过，隔离原生 PID 67354 为 46/46；未安装、真实音频与听感未验。见 [验收与审阅](qa/audio-lifecycle-114/README.md)。

2026-10-15 **Dock 图标满幅修正（已安装，PR 交付）**：改用不透明满幅 B 原稿，全部尺寸与 ICNS 已更新；沿用现有 0.4.1 二进制及签名安装。用户提供安装后真实 Dock 截图，确认灰色内框消失、画面填满；[验证与截图](qa/icon-fullbleed-20261015/README.md)。其他任务改动保留；用户已授权本次审阅验证后 squash 合并 #119，审阅无发现，资源复验通过。

2026-10-15 **#113 文件来源监控深化**：FileSourceMonitor 统一拥有来源开关、发现、接入、轮询、基线与失效状态；修复重启基线迟到和停用后指纹批次继续读取。实现 `237532f`，全量 355 通过/8 跳过，隔离原生 PID 92191 为 47 通过/1 跳过；未安装、未合并，真实来源与听感未验。见 [验收与审阅](qa/source-monitor-113/README.md)。

2026-10-15 **#116 已合并安装，重启补验通过**：Sonori 0.4.1 (5) 重启后无需重新连接或输入 Key，自动复用 ZCode 个人中国区登录刷新 Coding Plan 额度（当时 5 小时剩余 44%、周剩余 74%）；已保存手动 Key 实际查询成功，测试后恢复登录优先。重启后的 ZCode 原生客户端与 DeepSeek Harness headless 新回报均完成正文播放，实际声音分别为系统 Tingting 与 Gemini Aoede，既有声音及平台配置前后一致。未验电脑重启、登录过期、国际区、团队套餐、DSH desktop profile 或人耳听感。[完整证据与边界](qa/zcode-deepseek-20261015/README.md#2026-10-15--pr-116-安装后重启与真实播报补验)。

2026-10-15 **图标实际显示补验**：真实桌面确认 Dock B、菜单栏 C 正常；同步 #111 后 347 通过/8 跳过，原生 46/46，重新安装 0.4.1 (5)。用户授权待手机显示完成后合并两个 PR；[截图](qa/anime-icons-20261015/README.md)。

2026-10-15 **B/C 图标接入并安装 0.4.1**：按用户指定，Mac/Dock B、菜单栏 C；已生成全尺寸 ICNS 与 17/34px template，342 测试通过/8 跳过，原生隔离 48/48，沿用签名与生命周期入口安装。系统图标服务已返回 B，真实 Dock/菜单栏截图未取得；[证据与边界](qa/anime-icons-20261015/README.md)。手机版 A 在 sonori-ios 接入。

2026-10-15 **移除 Gemini CLI 来源**：按用户要求移除平台入口、hook 接收与安装目标，保留 Gemini 摘要/语音服务及既有历史数据。回归先失败后通过，全量 Swift 测试零失败（跳过保留）、安装器 6 项通过；该来源移除现已随 0.4.1 安装；B/C 图标实际显示通过，详见本页最新补验记录。
2026-10-15 **PR #108 审阅完成**：同步主线并保留双方追加文档，规范／需求复核无阻塞项；集成后全量测试 342 通过、8 跳过，新的隔离原生检查 PID 68703 为 46/46。用户已授权验证后合并，仍不安装、不改生产配置；[审阅证据](qa/grok-reading-language/README.md#pr-108-审阅补验)。

2026-10-15 **Grok 日文兼容与播报语言**（本 PR，未安装）：多语言 Grok 使用显式朗读目标解析运行时语言，覆盖兼容、试听、即时摘要与已准备文本；保留旧绑定和队列快照，不迁移配置。先失败后通过的 Ara 回归、请求体 ja 校验及隔离原生 46/46 见 [QA](qa/grok-reading-language/README.md)。真实日文听感待安装授权后的独立验收。

2026-10-15 **PR #105 审阅修复**：拒绝另一个标准安装位置已有包的重复安装；运行检查规范化路径别名；独立回收保留首错并继续，覆盖进程查询失败；原生验收绑定本次新 domain/PID 且拒绝空检查及 failed。20 项离线检查、14 项既有注册检查通过，最终原生证据见 [审阅补验](qa/app-lifecycle-20261015/README.md#pr-105-审阅补验)。用户明确授权检查通过后 squash 合并，不安装或改动现有 0.4.0／配置／数据。

2026-10-15 **开发／验收／安装入口统一（本 PR，未安装）**：新增 `app-lifecycle.py`，验收使用独立 Sonori QA 名称／UUID 身份及固定隔离参数，正常退出注销、异常遗留按所有权和锁回收；安装默认预览，运行中拒绝替换，回滚包 ZIP 化。本轮验收与未覆盖边界见 [QA](qa/app-lifecycle-20261015/README.md)。

2026-10-15 **额度提醒 + 看板不做 + 0.4.0**（`codex/quota-alert-1`）：Codex 额度低于 10% 系统语音提醒一次（Cursor/Qwen/Gemini 无本机数据源，记未知）；mac-board.md 未做部分标「不做」；构建默认版本 0.4.0。`swift test` 124 项 0 失败、5 跳过（含新增 QuotaAlertTests 9 项）。真实低额度播报未触发验证。

# Sonori 交接

2026-10-15 **菜单栏待播放计数与历史批量已读**（`codex/menu-queue-read-20261015`，PR 交付）：菜单栏按待播放队列计数，排除当前播放项，零条时隐藏数字；状态点与辅助功能文案同步使用待播放含义。历史页展示全部未读数并新增「全部标为已读」，跨筛选和最近 50 条范围一次性持久保存，保留正文与播放队列，新回报仍未读。验证与运行边界见 [QA](qa/menu-queue-read-20261015.md)。

2026-10-15 验收状态清理：隔离运行改用 UUID 身份与独占锁，正常退出（含 SIGTERM/INT）回收本轮目录和偏好域；硬中断遗留在下一次隔离运行时按标记和锁回收。显式 `--data-directory` 不删除，smoke JSON 证据保留。注册收尾首项失败仍尝试其他项，最终保留失败。历史残留按本次清单单独核对清理，不修改正式安装、数据或权限。验证与边界见 [本轮 QA](qa/verification-cleanup-20261015.md)。

2026-10-15 **Gemini 兜底实测与短摘要样例**：`--live-chain-acceptance` 新增仅本次运行生效的 `--inject-qwen-failure`（千问尝试在发请求前按 rejected 失败，不动钥匙串和设置），整链摘要改走生产路由 `SummaryRouting`。Helios 实跑（同一条 678 字真实 Codex 回报）：正常运行千问 83 字、Grok 16.1 秒；注入后 Gemini 接手 122 字、Grok 25.3 秒，均已播放。人耳听感未确认。

2026-10-15 **整链真实验收入口 `--live-chain-acceptance <回报文件>`**（`codex/live-chain-acceptance-1`）：隔离收件箱与偏好，只读 Sonori 钥匙串；先对千问、Gemini、Grok 各发一个最小请求，再把文件里的回报经千问摘要、Grok eve 合成并播放一次，结果写 `$TMPDIR/sonori-live-chain-<run>/result.json`，不记录 key。Helios 首跑（03:52 UTC+8，用最近一条真实 Codex 完成消息 678 字）：三家均可用；千问摘要 3.1 秒、Grok 合成 2.8 秒、音频 57.7 秒已播放，无钥匙串弹窗；人耳听感未确认。摘要偏长（约 300 字），未加长度约束。

2026-10-14 **验收记录硬规则与错题本格式 / [PR #93](https://github.com/semantic-craft/sonori/pull/93)**（已合并；本 PR 补记）：AGENTS.md 增加硬规则——每个 commit 正文和 PR 评论须写清回退测试、真实使用情况、没跑到的项目；动手前读 LESSONS.md，同一教训在 3 个不同日子出现则升为硬规则。LESSONS.md 自 2026-10-14 起新条目改用 magpie 四行格式；当日无新增教训条目。#93 当时未同步更新 HANDOFF/DECISIONS，本 PR 补齐进度与台账。

2026-10-14 **Mac 里程碑 1**（`codex/sonori-mac-milestone-1`，新 PR，不合并/安装）：基于已合并 PR #90，新增 OpenCode 2.x 原生完成插件并跑通真实 CLI → 插件 → App 去重 → 本地摘要/静音播放替身闭环；千问错误后串行 Gemini 备用，手选服务和取消保持原义；显示改为简短/详细、清甜/微醺并保留存储值；新增 [手机 API v1 文档契约](specs/phone-api-v1.md)。307 项 Swift 检查中 299 通过、8 跳过；在线模型、真实音频和旧 OpenCode 1.18.34 超时复验未完成。见 [本轮 QA](qa/mac-milestone-1/README.md)。

2026-10-14 **SONORI-HOOK-INGEST-1 / PR #90**（`codex/sonori-hook-ingest-1`，只交 PR，不合并/安装）：按用户决定移除 Claude 安装目标、接收适配、转录读取和平台入口；保留 Codex/Cursor/OpenCode/Gemini hooks 与 Antigravity 原有文件来源。四平台合成回报在原生隔离 App 重试去重；真实 Codex CLI 的 Stop 事件只存一条并触发摘要准备，在空的内存凭据处明确失败。OpenCode 无插件的真实 CLI 合成响应通过，本地插件加载在禁止外网的隔离环境中超时，端到端仍未验收。真实模型成功、生产配置和本机卸载不在本轮结果内。详见 [本轮验收与限制](qa/hooks-1/README.md)。

2026-10-14 **SONORI-ICON-GIRL-1**（`codex/sonori-icon-girl-1`，先看图，PR 不合并/安装）：imagegen 生成石板蓝底猫耳耳机小女孩及同造型单色 template，完整 AppIcon 尺寸集；状态点逻辑不变。289 项测试中 281 通过、8 跳过；两轮 UI 48/48。原生状态栏 Light/Dark 视图相同，不宣称黑白前景均已视觉验证。见 [图片与 QA](qa/icon-girl-1/README.md)。

2026-10-14 **SONORI-SETTINGS-TITLEBAR-1**（PR #86 已合并为 `a73c08a`，未由本工作区安装）：四个设置页共用原生全尺寸内容与透明统一标题栏，去掉右侧独有分隔线与底板台阶；只改窗口布局。测试 289 项中 281 通过、8 跳过；隔离烟测 48/48，真实浅深截图见 [QA](qa/settings-titlebar-1/README.md)。

2026-10-14 **SONORI-STATUS-PANEL-1**（PR #85 已合并为 `0d89da0`，未由本工作区安装）：原生状态面板，明确本机/远端/未知与不一致；白名单只读配置变化、5 秒防抖与可关提示音、有界 JSON 和 Seen 台账导出；默认关闭的自有 IOPMAssertion 保活，活动结束 120 秒释放。Amphetamine 5.3.2 无归属 API，故不调用 start/end。见 [QA](qa/status-panel-1/README.md)。

2026-10-14 **SONORI-PERF-COMPAT-1**（PR #84 已合并为 `9b3a614`，未由本工作区安装）：批量指纹轮询、原子批量收件、硬上限缓存与监控状态清理、来源日志限流；2 万条收件及双来源物理追加压力门禁、双 Bot 按音色完整 fixture 链路。合成微基准 CPU 0.509→0.155 秒，中断唤醒 30→30 未改善，保留轮询。见 [QA](qa/perf-compat-1/README.md)。

2026-10-14 **SONORI-SUMMARY-VOICE-1**（PR #83 已合并为 `51ad6de`，未由本工作区安装）：项目汇报编辑与日语语言守卫、默认千问 3.8、仅新来源的日语云端目录默认、三种表达风格及独立小状态文件、有界内存缓存。既有每 Bot 覆盖和来源接入保留；真实 inbox 性能专项仍待授权。当前证据与未验收项见 [QA](qa/summary-voice-1/README.md)。

2026-10-14 **SONORI-LITE-1**（PR #82 已合并为 `c4f2781`，未由本工作区安装）：回报 30 天/2000 条保留（置顶说话者例外）、孤立旧连接/零时间戳清理；v4 manifest + 正文分离，旧格式自动迁移；JSONL 首次 128 KiB 尾读、后续重叠增量与稳定 ID；17pt 猫头/6pt 状态点/未读数，石板蓝白猫 App 图标。[PR #82](https://github.com/semantic-craft/sonori/pull/82) 追加已修搜索：269 项测试 261 通过、8 跳过；隔离 UI 两轮 48/48（PID 44788、56340），设计检查通过。菜单点固定橙/蓝/紫，已附真实系统 Light/Dark 下的原生状态栏视图快照（不是全桌面截图，逐态点色仍待视觉确认）。fixture 大小 6.05→4.46 MB，20 次更新写入 120.97→9.34 MB；真实收件箱副本及 main/PR 各 5 分钟 CPU/RSS 对比待用户确认授权，CPU/内存未验证。v4 不支持旧 App 直接回读，裁剪不可恢复。详见 [本轮证据与边界](qa/sonori-lite-1/README.md)。

2026-10-13 用户要求合并全部未合并 PR：草稿 PR #64（MiMo TTS 与 SON-10 实机验收记录）并入 main；下面 #64 条目里的「不合并」是当时的约束，已由用户解除。

2026-10-13 摘要服务新增「千问 Qwen 3.8（中国区）」：走 DashScope 兼容接口，模型 qwen3.8-flash，关闭 thinking，可沿用千问语音的密钥；已做一次真实摘要验收，见 [QA](qa/summary-qwen38-cn-20261013.md)。

2026-10-13 来源默认关闭：新增平台（目前为 Grok Build）需用户在设置里主动启用才扫描、接收与播报；老平台白名单保持原状，升级不改变；已有 Grok Build 连接保留但停用。见 DECISIONS「新增来源默认关闭」。

2026-10-13 来源失败与对齐：Cursor 新增无 `role` 的 `turn_ended` 尾行、Codex 把结束的会话挪进 `archived_sessions/`，两者让平台显示「出错」，现已容忍/追踪；单条失败不再让整个平台「出错」。阵容文件夹行与成员行图标格、inset、尾列统一。新增平台 Grok Build（`grok-build`，只读 `~/.grok/sessions/*/*/chat_history.jsonl`）。见 [QA](qa/source-failures-alignment-grokbuild-20261013.md)。

2026-10-13 PR #65 自动评审 P2 收尾：进程检查拒绝或 LaunchServices 注销失败时，两个构建脚本的注册收尾仅告警，不再把已经成功的编译/签名误报为构建失败。独立清理命令仍保留非零错误码，进程状态不明时不注销；真实编译/签名/验签错误保持失败。13 项脚本测试通过，AGY 只读复核无发现；见 [验证记录](qa/app-entry-dedup-20261013.md#pr-65-p2-清理错误不应导致构建失败)。

2026-10-13 启动入口去重（[PR #65](https://github.com/semantic-craft/sonori/pull/65)，检查与 AGY 复评完成）：构建收尾仅注销本工作区输出；新增安装/验收收尾命令，保留指定日常安装、跳过运行中的验收包。保持 PR #63 的签名、bundle ID 与所有 App/证据文件不变；不动权限或钥匙串。用法见 [安装收尾](INSTALL.md#安装与验收后的启动入口收尾)。Swift 源码不变；9 项离线脚本回归、bash 语法与差异检查通过，真实安装路径 dry-run 通过，不启动真实 App。AGY 只读评审返回三项发现：已修复构建退出状态、主目录软链规范化；ps comm 短名判断被本机 comm/ucomm 对照证据否定，修订经 AGY 复评无剩余发现，见 [验证记录](qa/app-entry-dedup-20261013.md)。

2026-10-13 PR #64 重播补证：Mac 已解锁，按用户要求依次重播 Ara/Aoede，保持绑定和暂停队列；用户实际听到一段中文、一段日文，先前双日语标记已纠正，专属声音接受尚未确认。[重播证据](qa/son10-acceptance-live-20261013.md#用户要求重播)。

2026-10-13 [PR #64](https://github.com/semantic-craft/sonori/pull/64) 续接：用户完成 Touch ID 后，OpenAI/MiMo/普通 Grok/Gemini 摘要已保存，本轮正常 dist 八个声音供应商连接通过；生产 MiMo TTS、Grok/OpenAI ASR、Gemini 音频转写通过，MiMo ASR HTTP 402 未通过。中文摘要事实保留，日语摘要有“真实来源→音源”的范围偏差。签名匹配后当前声音设置可打开；未改 ACL、未换安装包。**Mac 随后锁屏，剩余 GUI 补验需用户解锁；两种日语声音的人耳确认仍待回复，#9 和草稿 PR 继续开放，不合并。** 详见 [当前验收](qa/son10-acceptance-live-20261013.md)、[服务商结果](qa/providers-live-20261013.md)。首轮情况保留在下文。

2026-10-13 SON-10 本机验收与服务商增量（[PR #64](https://github.com/semantic-craft/sonori/pull/64)，`codex/son10-live-qa-20261013`）：新增 MiMo TTS 适配器、8 个中英预设与 OpenAI/MiMo 开发变量；六家/Edge 中六个日语合成请求通过（Gemini、Grok、MiniMax、豆包、OpenAI、Edge），MiMo 中文请求通过，千问所取 CLI key 被拒，但原 App 的既有 key 连接成功并完成 3.1 日语试听；Gemini/MiniMax/豆包/Grok 的原 App 连接测试亦通过。真实界面已检查深色、系统字号及辅助功能开关，Edge 首次确认通过；Codex/Cursor 来源错误和 dist 声音设置的钥匙串读取阻塞只记录。**全服务商 App 配置、ASR、摘要和完整 SON-10 尚未完成，1Password 正需用户 Touch ID；#9 保持开放，不合并 PR。** 见 [真实矩阵](qa/son10-acceptance-live-20261013.md)、[逐家结果与接续](qa/providers-live-20261013.md)。

2026-10-13 性能与声音：[#56](https://github.com/semantic-craft/sonori/pull/56) 修复真实数据（500+ 说话者）下阵容卡顿与空闲高 CPU（85% → 约 2%，打开阵容约 0.4 秒），旧积压按来源时间折叠进 7/30 天清理；[#58](https://github.com/semantic-craft/sonori/pull/58) 修复启动时沿用的 Codex 会话标题退回「项目 · 会话」、`<user_action>` 标题、平台详情页只列最近 30 个连接（数百行曾拖慢界面与自动化操作），并降低写盘/扫描时的瞬时内存。日语声音分配见 [VOICE-CAST](VOICE-CAST.md)。测量用 `--data-directory`（真实数据副本）与 `--open-lineup` / `--open-lineup-after`（只用于 QA）。

2026-10-13 Grok 普通启动增量：可选本机打包入口把 1Password 加载放进 App 内，直接打开即可使用 Grok；保留普通发行包凭据行为。LaunchServices 启动及 Helix/Eve 实播通过，见 [QA](qa/grok-direct-launch-20261013.md) 与 [安装入口](INSTALL.md#helios-的本机-1password-版本)。

Grok 完整接入增量（[PR #34](https://github.com/semantic-craft/sonori/pull/34)，双轴审阅与最新 S5 主线复验通过）：28 音色含 Helix；1Password 显式开发入口；真实 28 音色 TTS、ASR 转写和 release 包 Helix/Eve 原生播放通过。人耳听感待用户确认，不新增录音功能，本轮用户追加授权合并并更新本机，安装结果附 PR。见 [验收与启动入口](qa/grok-live-20261012.md)。

## Sonori 是什么

常驻 macOS 菜单栏的智能体回报收件箱：按稳定身份配置声音，普通完成播提示音，里程碑读原文或摘要；来源由用户选择后只读接入。

## 当前状态

本文件是唯一进度来源（2026-10-13）。菜单栏、阵容、来源设置、摘要、多服务商语音和首次引导已实现。审阅修复已由 [PR #27](https://github.com/semantic-craft/sonori/pull/27) 合并为 `dedb8c6`。原型 [PR #28](https://github.com/semantic-craft/sonori/pull/28) 已 squash 合并为 `87404d7`；用户于 2026-10-12 21:29 选定 Pearl。Pearl 原生外观是已交付的历史基线；随后按 S1–S8 完成平台列表、检查器、历史弹出层与设置重组，当前交付和待验项目见下方「界面重做 S1–S8」。

已修复摘要凭据保留/删除、Codex 坏记录与轮询基线、播放结果写盘失败后的恢复；Edge 首次发送前披露并确认；胶囊可关闭，只在当前 Space 显示单行标题。冒烟改为三态和 PID 文件。删除未使用的 SonoriUI、风格配置及图片。验证证据见 [本轮 QA](qa/review-fixes-20261012.md)。

Edge 依赖微软非官方端点，可能整段失效；免 Key 不等于离线。构建、隔离检查通过不等于真实来源、模型质量、人耳听感或正式发行验收。

## 关键文件地图

- `Sources/SonoriApp/`：`SonoriApp.swift` 入口；`MenuBarShell.swift` 窗口/胶囊；`PlaybackController.swift` 播放；`AppModel.swift` 轮询；`TextServiceCredentials.swift` 摘要凭据；`VoiceServices.swift` 语音与 Edge 确认。
- `Sources/SonoriCore/`：收件箱、稳定身份、来源读取、摘要与朗读配置。
- `Sources/SonoriAudio/`：音色目录、服务商合成与分块队列。
- `Tests/`、`scripts/build-app.sh`：回归测试与打包；`docs/qa/`：历史证据；`prototype/ui-directions/`：审美原型，非产品实现。

## 构建与运行

- 开发版用 Apple Development 身份签名，指定要求固定，钥匙串的“始终允许”在重建后依然有效；钥匙串条目在第一次读取时会转为 App 自己所有（详见 DECISIONS 2026-10-13）。不要把开发版改回 ad hoc 签名。

macOS 14+、Swift 6；在仓库根目录用非 login shell，不加载凭据：

```sh
swift build
swift test
bash scripts/build-app.sh
python3 scripts/app-lifecycle.py run --preview lineup
```

以上运行隔离实例；普通使用为 `open ~/Applications/Sonori.app`。产物仅 ad-hoc 签名，不复制到 Applications。冒烟结果在系统临时目录 `sonori-m1-smoke-<PID>.json`，核对 PID、三态结果与跳过原因。

- 2026-10-13：两个窗口恢复系统侧栏切换按钮（bordered 按钮样式只作用于列内，不再影响 toolbar）。

- 2026-10-13：摘要朗读加播报风格（标准/严肃/撒娇/慵懒），发音功能不少于 VibeBuddy；说话者抽屉加风格、语速、音量。对照表见 docs/qa/tts-style-parity-20261013.md。

## 剩余工作（按优先级）

- 2026-10-15：#95 已定不接 Fish Audio，云端朗读用现有 Grok TTS，Edge 继续兜底。待办：在 Helios 上用 [试听说明](qa/grok-edge-listening.md) 确认中文听感；`--listen-samples` 已加（未做真实合成）。

0. **界面重做 S1–S8 已完成实现**（[UI-PLAN](UI-PLAN.md)）：S1 [#31](https://github.com/semantic-craft/sonori/pull/31)、S2 [#32](https://github.com/semantic-craft/sonori/pull/32)、S3 [#33](https://github.com/semantic-craft/sonori/pull/33)、S4 [#35](https://github.com/semantic-craft/sonori/pull/35)、S5 [#36](https://github.com/semantic-craft/sonori/pull/36)、S5.5 [#41](https://github.com/semantic-craft/sonori/pull/41)、S6 [#39](https://github.com/semantic-craft/sonori/pull/39)、S7 [#45](https://github.com/semantic-craft/sonori/pull/45) 已合并。S8 已开 [PR #47](https://github.com/semantic-craft/sonori/pull/47)（`codex/ui-s8-20261012`，待复核、未合并）：统一平台／说话者／我的分组／提示音／朗读文案，补齐状态值、选中提示、选行焦点与组件 Preview，删除 Pearl 和死代码，设计检查零排除；[本轮验证与截图](qa/ui-s8/README.md)。S8 不自行合并，#9 保持开放。**待用户真机检查：VoiceOver 完整操作、深色模式、真实多平台来源、自动接收行为、系统字号与可点区域**；另需在系统完整键盘导航、增强对比度和减弱动态效果下走完整流程。实现完成不等于这些项目已验收。 **S8 已合并** [#47](https://github.com/semantic-craft/sonori/pull/47)（`ff6bdf2`）。**S9 已开 PR**（`codex/ui-s9-20261012`，待复核、未合并）：修正平台长名称、中文相对时间、试听停止入口、历史工具栏与底部状态布局；[验证与截图](qa/ui-s9/README.md)。**S10 已开 [PR #50](https://github.com/semantic-craft/sonori/pull/50)**（`codex/ui-s10-20261012`，待复核、未合并）：Codex 名称跳过系统前导；未来时间与 5 秒以内显示「刚刚」，菜单栏、阵容、历史共用实现；[验证与截图](qa/ui-s10/README.md)。 **S11 已开 [PR #51](https://github.com/semantic-craft/sonori/pull/51)**（`codex/ui-s11-20261012`，待复核、未合并）：三平台共用 `SessionTitle` 清理会话标题，保留真实用户文本，空值回退「项目 · 会话」；[本轮验证](qa/ui-s11/README.md)。

1. 用户真机检查 [#9](https://github.com/semantic-craft/sonori/issues/9)：按 [SON-10 矩阵](qa/son10-release-acceptance.md)逐项确认真实来源、离线补收/恢复、Grok 与韩语试听、摘要质量、VoiceOver、首次安装及登录项；补测本轮 Edge 确认、胶囊关闭与切换 Space。公开签名/公证另行决定。
2. Pearl 为历史外观基线，已由 S1–S8 的平台列表、检查器和历史弹出层替代；历史证据见 [Pearl QA](qa/pearl-ui-20261012.md)，当前界面验证见 [S8 QA](qa/ui-s8/README.md)。
3. 后续按真实需求处理审阅 P2 的历史容量/主线程持久化、队列满提示及来源/URL 边界；本轮不增加存储架构、测试框架或 CI。

## 工作规则

分支 + PR；只用 squash 合并；绝不推送 main，绝不合并自己的 PR。本轮小修复分支为 `codex/ui-s11-20261012`，推送明确指定该分支，不沿用历史分支命令。不放任何密钥/机密，不读真实来源配置或试用真实凭据；只用现有 fixture 和内存凭据。只为真实修复的 bug 加必要测试。保留他人改动，决定追加到 [DECISIONS.md](DECISIONS.md)；项目约束见 [AGENTS.md](../AGENTS.md)。

## 2026-10-13 · 平台说话者
- 新文件 `Sources/SonoriCore/PlatformSpeaker.swift`；`resolvedProfile`、`assignVoice` 会把合并会话导向平台说话者。阵容墙只列说话者；抽屉对平台说话者显示合并的会话列表。
- 测试：`Tests/SonoriCoreTests/PlatformSpeakerTests.swift`；SourceMonitor/MultiSource 测试已按说话者计数更新。

## 2026-10-13 · 说话者最新回报
- `AppModel.latestReport(_:)` / `latestReportDate(_:)` 对平台说话者汇总其会话；测试 `Tests/SonoriAppTests/PlatformSpeakerLatestReportTests.swift`。

## 2026-10-13 · 抽屉会话列表
- `LineupVoiceDrawer` 平台说话者的「会话 · N」区直接显示最近 8 个会话。

## 2026-10-13 · 侧栏计数/标题区/行副标题
- `SonoriActionRow` 在 listSelection 下把动作浮在行上；`SidebarEntry` 标题 layoutPriority；`AppModel.latestReportSubtitle`；测试 `LineupSidebarLayoutTests`（像素级右边线比对 + 副标题）。
- 安装位置：用户实际运行 `~/Applications/Sonori.app`，与 `dist/` 同步替换。

## 2026-10-13 · 发布 0.3.0
- 发布说明在 `docs/releases/v0.3.0.md`。安装版 `~/Applications/Sonori.app` 就是这一版。

## 2026-10-13 · SON-09 遗留推送
- 补合 `codex/son09-installation-evidence` 上 PR #24 之后的那条文档提交：注销后自动启动的验收由用户延后。

## 2026-10-13 · 陌生用户可用性（P1/P2）
- 已做：首次引导列出平台路径与检测状态、无来源可试听并继续；开发版凭据代码与正式版隔离（编译条件 + 发布检查）；Edge 失败改用系统声音并提示；README 写明 macOS 14+。
- 仍待：P0 Developer ID 签名与公证、公开下载渠道（需要用户账号）。

2026-10-15 **ZCode / DeepSeek Harness**（`codex/zcode-deepseek-integration`）：新增默认关闭的两家完成回报、独立平台音色与品牌图标；ZCode 原生 Stop 安装目标和 DSH 无依赖插件包；智谱/Z.ai Coding Plan 5 小时、周额度安全输入、分区钥匙串、5 分钟刷新及低于 10% 一次提醒。上游固定契约、启用方法、验证与边界见 [本轮 QA](qa/zcode-deepseek-20261015/README.md)。初版仅 fixture；用户随后明确授权审阅修复 #107、验证后合并安装并跑真实接入。

2026-10-15 **PR #107 审阅修复**：修正 DSH services 注入/并发丢失、ZCode Stop 中间正文与最终 anchor、process hook、跨窗口额度重提醒。347 项全量 339 通过/8 既有跳过，原生隔离链路通过。安装与真实上游验收记录见本轮 QA。

2026-10-15 **真实接入验收续修**：#107 已合并并安装；DSH 真实模型回报已收到。平台音色菜单实际卡顿，sample 显示选中 getter 每项反复取系统音色，改为页面快照和一次 selection 计算；继续原生验收。

2026-10-15 **客户端额度凭据复用**：按用户指定 zcode-acp 方式新增客户端读取，支持旧 config.json 与新版 provider_config.json 的明确 API Key provider；按区域匹配官方主机，多密钥拒绝猜选，新配置存在不回退旧配置。手动配置仍可用，已保存密钥可一键恢复。此机器两种 provider 配置都没有可用条目，因此客户端读取只能验证明确的缺失状态，不能宣称免输入查询成功。两家真实回报正文播放均已确认（DSH Aoede zh-CN；ZCode 系统语音），人耳听感未验收。详情见本轮 QA。

2026-10-15 **ZCode 已有登录额度**：补齐 #111 只查 provider 的缺口。客户端模式优先读取加密 OAuth 与当前账号的个人 Coding Plan 项目定位，换取短期令牌后查询额度，查询前后核对账号；无登录时保留旧客户端 API Key 路径。手动 Key 保留，明确切换，不自动混用账号。只支持已由 ZCode 建立的个人项目定位；团队/缺少定位提示打开客户端额度或手动备用。不创建长期 Key，不写客户端文件。用户已授权验证后合并安装。
