# Sonori 交接

## 当前状态（2026-10-18，#166 决策）

- **内存验收口径：** 本版不再把“相对固定启动基线一小时增长 ≤50 MiB”作为硬发布门槛；App 内 [#141](https://github.com/semantic-craft/sonori/issues/141) 的 50 MiB 运行健康告警与原始数据继续保留。此前 [61.02 分钟原生测量](https://github.com/semantic-craft/sonori/blob/4d2587313141b32bb22450b8139e2d075243e3e8/docs/qa/window-allocator-20261017/README.md)相对原始约 39.5–39.7 MiB 基线增长 **67.69–67.89 MiB**，按旧固定基线判据失败，不能改写为通过。末点 107.39 MiB、内核峰值 137.33 MiB；第 10–60 分钟净 -2.95 MiB、末 10 分钟 +5.14 MiB（含重开取数），两个活堆样本 +0.30 MiB。首次使用驻留是真实成本；这些数值不证明零泄漏，也没有把框架缓存、分配器碎片和测量扰动完全分开。发布时结合首次使用成本、暖机后趋势、峰值和用户可感知故障作风险判断；不另设任意替代数字，发现新的持续增长或内存压力证据再定向修复。[决策](DECISIONS.md)、[工单 #166](https://github.com/semantic-craft/sonori/issues/166)。
- **下一步：** [#167](https://github.com/semantic-craft/sonori/issues/167) 在 #166 完成后收束 [PR #162](https://github.com/semantic-craft/sonori/pull/162)，只保留有证据的独有性能改动，不宣称现有窗口补丁已改善首次开窗；[#159–#161](https://github.com/semantic-craft/sonori/pull/164) 的独立草稿 PR 和 [#165](https://github.com/semantic-craft/sonori/pull/165) 的设置键盘草稿 PR 各自审查。[#168](https://github.com/semantic-craft/sonori/issues/168) 可并行补阵容与设置 VoiceOver 实际导航。[#9](https://github.com/semantic-craft/sonori/issues/9) 的真实凭据、断网补收和两位 bot 人耳听感仍待完成；不安装、不合并、不关闭 #9。没有新实质性候选时不再跑一小时或重启已停止的窗口微调。

## 历史状态快照（2026-10-16；以上方当前状态为准）

- 历史详情 A + C 阅读布局已由 PR #128 squash 合并为 `cf0bc64`；验证与边界见 [本轮 QA](qa/history-detail-ac/README.md)。
- 播放阶段可见化 #130（子项 #131–#134）已由 PR #144 squash 合并为 `392b31b`：状态灯、限流一次短退避、失败原因归并、清空待播与删除密钥二次确认。合并前在 macOS 本机 `swift build` 与 `swift test` 通过（176 项 XCTest、58 项 Swift Testing，6 项按条件跳过）；VoiceOver 朗读、真实限流倒计时观感与减弱动态静止效果未在真实界面验证。新代码尚未安装。
- 开放工单：#9 发布验收（人工项见下），以及性能规格 #135 与实现子项 #139（#143 已于 2026-10-16 以 not planned 关闭）。#136 变更集与后台写入器已由 PR #147 squash 合并为 `8752028`；#141 运行健康自检已由 PR #149 squash 合并为 `0988bd8`；#137 SQLite 收件箱已由 PR #150 squash 合并为 `0271889`；#140 按活跃度轮询已由 PR #151 squash 合并为 `c809c60`；#142 URLSession 复用已由 PR #146 squash 合并为 `5b5ef4f`；#138 冷热分层保留与历史分页已由 PR #152 squash 合并为 `b8b9e20`。
- #141 运行健康自检（已合并 `0988bd8`）：SonoriCore 新增纯阈值映射 `HealthAssessment`、1440 条内存环形缓冲与可注入探针／时钟的 `HealthSampler`；状态面板新增「运行健康」分段与顶部摘要，Markdown 导出带同一节；每小时写盘直接读 #136 的 `InboxStore.writtenBytes`；MetricKit 诊断摘要写 OSLog（每类 60 秒限流），隔离实例不订阅。
- #140 按活跃度轮询与连接休眠（已由 PR #151 squash 合并为 `c809c60`，#140 已关闭）：SonoriCore 新增纯函数 `SourceActivityPolicy`（2 分钟内活跃每轮、2–30 分钟温 15 秒、30 分钟–24 小时闲 60 秒、超过 24 小时休眠）；`FileSourceMonitor` 自带轮询循环，睡到最早下次检查（有活跃连接时 ≤3 秒，10% 容差只提前不推后），会话清理与来源发现改由 `NSBackgroundActivityScheduler`（60 秒、容差 30 秒）触发。休眠只限来源发现列出的 Codex／Cursor／Grok Build／Grok Bot 文件；发现看到修改时间变化即接回活跃层并保留基线。App 的播放／额度／勿扰 3 秒循环未改，中断唤醒预计不改善。
- #138 冷热分层保留与历史分页（已由 PR #152 squash 合并为 `b8b9e20`，#138 已关闭）：内存热区只留最新 2000 条非置顶回报，超出的回报留在 SQLite 冷区（`reports.hot = 0`）而不是删除；冷区按接收时间保留 30 天，另有 200,000 行／512 MB 上限，从最旧一侧裁剪，每分钟清理时在写入器队列上执行；每次裁剪把条数与新的最早日期记入 `meta.last_cold_trim`，状态面板「历史裁剪」行显示「已裁剪 N 条，最早保留到 某日」，没有裁剪不显示。历史页改为每页 50 条分页（接收时间倒序、同一时间按 ID），「较早／较新」翻到热区以外、30 天以内的回报；冷区回报可标已读和重播（重播时回到热区，待播期间不被淘汰）。菜单栏「最近 6 条」改读热区有序索引，`update` 不再全量排序。
- #139 未改档案自动清理（已交 PR，分支 `feat/139-profile-cleanup`，`Closes #139`，待评审）：在既有 `InboxStore.cleanUpSessions` 上收紧并补齐三条件合取——仅当档案从未被用户改动（音色、昵称、置顶、自动朗读、风格、朗读设置、里程碑规则、分组、头像任一保存过的选择均算已改动）、热区与 SQLite 冷区 30 天内均无其回报（冷区按 identity 在写入器队列查询 `latestReceivedAt`，主线程不等待）、且无活跃或温连接（`SourceActivityTier.active`／`.warm`）时自动删除；用户改过的档案永久保留，置顶说话者下的档案不删。`overridesDefaults` 缺省的旧档案按实际保存的选择判断，不再一律视为已改动。删除档案后复用 `InboxRetention.apply` 清理超过 30 天的孤立连接，保留 `disconnectedSessions`、来源开关与每个 Bot 的选择；被删会话之后再次产生新回报时按新档案接回并正常入队播报。`InboxColdTrim` 与状态面板「历史裁剪」行新增本次清理的档案计数（`清理 M 个档案`）。本机已完成红绿回退验证与全量 `swift test`。

### 下一步：长时间常驻健康（#135）

按依赖分两条线推进，每张子工单一个 PR：

1. ~~#142 URLSession 复用~~：已由 [PR #146](https://github.com/semantic-craft/sonori/pull/146) squash 合并为 `5b5ef4f`。
2. 存储主线：~~#138 冷热分层与历史分页~~（[PR #152](https://github.com/semantic-craft/sonori/pull/152) → `b8b9e20`）→ #139 未改档案清理（已交 PR 待审）。#141 的存储上限待改为数据库大小与冷区行数。
3. ~~收尾门禁：#143 压缩 24 小时运行~~：已于 2026-10-16 以 not planned 关闭（按用户要求去掉无收益测试：与实际风险不相称，各子项行为测试已覆盖）。
   `InboxChangeSet.diff` 在 20,000 条规模下每次 `update` 的主线程开销（PR #147 审查建议第 3 项）不再专门做门禁测量，日常使用中观察，明显时再优化。

#135 当前进度（2026-10-16）：

| 工单 | 负责方 | 状态 |
|---|---|---|
| #142 URLSession 复用 | 云端代理 | 已合并：[PR #146](https://github.com/semantic-craft/sonori/pull/146) → `5b5ef4f`，#142 已关闭。真实语音连读与文本服务停用后重开的摘要未验证 |
| #136 后台写入器 | 本机代理（ZCode） | 已合并：[PR #147](https://github.com/semantic-craft/sonori/pull/147) → `8752028`，#136 已关闭 |
| #141 运行健康自检 | 云端代理 | 已合并：[PR #149](https://github.com/semantic-craft/sonori/pull/149) → `0988bd8`，#141 已关闭 |
| #140 按活跃度轮询 | 云端代理 | 已合并：[PR #151](https://github.com/semantic-craft/sonori/pull/151) → `c809c60`，#140 已关闭 |
| #137 → #138 → #139 | 云端 / 本机代理（agy） | #137 已合并：[PR #150](https://github.com/semantic-craft/sonori/pull/150) → `0271889`；#138 已合并：[PR #152](https://github.com/semantic-craft/sonori/pull/152) → `b8b9e20`；#139 已交 PR（`feat/139-profile-cleanup`），本机 `swift test` 与回退验证通过，待评审 |
| #143 | — | 2026-10-16 以 not planned 关闭 |

#138／#139 之后的已知边界：健康自检的存储上限仍按旧口径计算，改为数据库大小与冷区行数留给 #141 的后续；历史页顶部「未读 N 条」与「全部标为已读」按钮的可用状态只看热区，按钮本身会同时标记冷区。

本文件是唯一当前进度入口。核对日期：2026-10-16；最新安装验收基于 PR #125 squash 主线 `25e78d4`，实测安装产物单独绑定二进制哈希。历史决定见 [DECISIONS](DECISIONS.md)，工程约束和命令见 [AGENTS](../AGENTS.md)，教训见 [LESSONS](../LESSONS.md)。

本轮真实 Grok 验收：九平台默认音色已配置，九来源均有真实新回报正文 `played`，包含 Grok Bot 中文到日语和 Yobiru 跨机投递；Grok Build 临时测试 Rex 后恢复停用。指定 10 条待播已清空，操作前后 2,000 条历史 ID 全保留；重播、正文暂停／恢复／跳过、重启配置与 Codex 离线静默补收已验。OpenCode 缺少本机 V2 插件，已通过现有安装器接好并完成 Leo 实播。集合字段换序不是配置丢失。另发现摘要成功断言和 Cursor／Grok Build 缺失时间问题。详见[本轮证据及未验范围](qa/grok-e2e-20261015/README.md)，不据此宣称 #9 全部通过。

本轮代码补丁已随 PR #125 合并并更新本机安装：摘要提示区分测试用途与已证实结果，更新生成缓存；Cursor 无 timestamp 和 Grok Build UUIDv4 使用明确的未知来源时间，接收时间单独保留，衔接保留、重启、去重、最新回报与轮询活跃窗口，不改写旧历史或身份算法。分别见[摘要回归与线上未验边界](qa/summary-faithfulness-20261015.md)、[时间与轮询红绿回归](qa/e2e-cursor-time-20261015/README.md)。这些原回归记录保留当时未安装边界，安装后新证据见下。

集成代码 `b325d52` 已通过构建、打包、378 项测试（10 项既有 opt-in 跳过、0 失败）及 46 项隔离原生检查；规范与需求两轴复核无新增发现。打包注册清理警告及后续无残留检查均保留在[集成证据](qa/grok-e2e-20261015/README.md)。该轮为离线与隔离验证，安装后补验另记。

PR #125 两轴复审无新增发现、26 项相关回归通过，已 squash 为 `25e78d4` 并安装。OpenCode、Cursor 缺失时间、Grok Build UUIDv4 的真实新回报均 Grok 完整播放；Gemini 两个中文样本（含原反例同文）未虚构成功，Eve 正文完成。重启后受控记录和设置保持；Grok Build 恢复停用。升级正常补收触发既有 2,000 条历史上限，不声称所有升级前 ID 保留。见[安装后证据与剩余边界](qa/pr125-installed-acceptance/README.md)。

PR #126 修正一处证据文件名引用后已 squash 为 `9bb5c64`。#9 新补验：日语 Gemini 样本与 Ara 正文、Antigravity Altair 新实播、Grok Bot/Antigravity/Cursor App 离线静默补收，以及 Sonori 出站受限失败不换声／正常重开后新回报恢复播放均完成；设置保持、队列 0。键盘全流程和胶囊操作未通过，不冒充完成。详见[自动验收与人工清单](qa/son10-auto-20261016/README.md)。

## 版本与交付

| 层次 | 已确认状态 | 边界 |
|---|---|---|
| GitHub 发布包 | v0.3.0，2026-10-13 发布；[发布说明](releases/v0.3.0.md) | 0.4.1 尚无 GitHub Release；已有下载包不等于 Developer ID 签名、公证或陌生用户验收完成 |
| 本机安装 | `~/Applications/Sonori.app` 为 0.4.1 (5) | 同版本号曾多次更新，以验收中的二进制哈希定位；不据版本号推断包含最新 main |
| 主线 | PR #118–#129、#144 均已合并 | 合并、安装、真实来源验收和人耳确认分别记录 |
| 重复 PR | #110 已关闭，其 Gemini CLI 退役改动由 #112 合并 | 不再重复合并旧分支；Gemini 摘要与语音仍保留 |
| 文档清理 | PR #124 已审阅修复并 squash 合并为 `9c2f367` | 其他工作目录和未提交改动保留；文档合并不代表 #9 已验收 |

## 已合并能力与证据

Sonori 常驻菜单栏，按稳定身份接收智能体回报，提供平台／说话者列表、声音检查器、历史弹出层、摘要、多服务商语音和首次引导。关闭窗口不退出；昵称不作为身份键。

| 范围 | 交付与证据 |
|---|---|
| 界面 | S1–S11 已合并；[UI 计划](UI-PLAN.md)保留历史设计。收尾见 [S8](qa/ui-s8/README.md)、[S9](qa/ui-s9/README.md)、[S10](qa/ui-s10/README.md)、[S11](qa/ui-s11/README.md)及[设置标题栏](qa/settings-titlebar-1/README.md) |
| 播放与目录 | #114 / PR #120 统一 AudioExecution；#115 / PR #121 统一 VoiceDirectory。见[音频生命周期](qa/audio-lifecycle-114/README.md)、[音色目录](qa/voice-directory-115/README.md) |
| 来源 | #113 / PR #118 集中 FileSourceMonitor；PR #122 修复 Antigravity 已知非完成终态。见[来源监控](qa/source-monitor-113/README.md)、[终态验收](qa/antigravity-terminal-reasons-20261015.md) |
| 新来源与额度 | PR #107/#111/#116 接入 ZCode、DeepSeek Harness 和 ZCode 已有登录额度查询；PR #117/#123 补验。见[真实接入及更新后证据](qa/zcode-deepseek-20261015/README.md) |
| 图标 | PR #112 接入 B/C，PR #119 修正 Dock 满幅；见[图标接入](qa/anime-icons-20261015/README.md)、[安装后截图](qa/icon-fullbleed-20261015/README.md) |
| 计数与验收入口 | PR #104 菜单栏显示待播放数、历史批量已读；PR #103/#105 管理隔离实例与回收。见[计数](qa/menu-queue-read-20261015.md)、[清理](qa/verification-cleanup-20261015.md)、[生命周期](qa/app-lifecycle-20261015/README.md) |
| 语言与摘要 | PR #108 修复 Grok 日文兼容与朗读语言；千问主服务、Gemini 串行备用及摘要长度调整已合并。见[语言回归](qa/grok-reading-language/README.md)、[Mac 里程碑](qa/mac-milestone-1/README.md) |

最近一次真实补验按安装产物定位：ZCode 登录优先额度刷新、ZCode 原生客户端与 DSH headless 新回报正文播放通过；声音、朗读及平台配置一致，队列恢复原暂停状态。结果是历史证据，本次文档清理未重跑；重启、手动 Key、真人听感等覆盖范围以各轮 [QA](qa/zcode-deepseek-20261015/README.md) 为准。

## 剩余工作

发布验收工单为 [#9 SON-10](https://github.com/semantic-craft/sonori/issues/9)；性能工作见上文 #135 计划。按 [SON-10 矩阵](qa/son10-release-acceptance.md)和[本机补验](qa/son10-acceptance-live-20261013.md)补齐，不把局部成功提升为全项通过：

- 九来源真实正文链路、跨机 Yobiru 与 Codex App 离线补收已有本轮证据；四个主要来源的 App 离线补收已分轮验证；本轮进程级出站拒绝／恢复另有证据，整机断网及其他来源离线行为仍待逐项验证。
- 至少两个 bot 的专属声音经用户听过并确认；Grok／韩语、中文 Grok 与 Edge [试听](qa/grok-edge-listening.md)、摘要与译文质量仍按证据逐项验收。不接 Fish Audio 的决定保留。
- VoiceOver 完整导航、纯键盘流程、系统字号、增强对比度／减弱动态效果，以及胶囊关闭与切换 Space。
- 首次独立安装及登录项：已有局部证据，注销后自动启动仍待补验；公开签名、公证和发行另行决定，不属于 #9 的公开发布承诺。
- 服务商遗留：MiMo ASR 的 HTTP 402、日语摘要范围偏差见[逐家结果](qa/providers-live-20261013.md)，不能因 PR 已合并勾选通过。

性能已立项为 #135；队列满提示、来源／URL 边界按真实需求处理；历史审阅建议不自动成为已批准新里程碑。当前构建、隔离运行和安装入口统一见 [AGENTS](../AGENTS.md) 与 [INSTALL](INSTALL.md)，本页不重复签名或安装命令。

## 历史证据导航

历史 QA、审阅、截图和结构化结果全部保留原路径；其中“未合并”“未安装”描述对应当时受验版本，不是当前待办。旧 HANDOFF 全文可从 Git 基线 `0cf5b44:docs/HANDOFF.md` 追溯。

- 初期 UI 与移植：[审阅修复](qa/review-fixes-20261012.md)、[Pearl](qa/pearl-ui-20261012.md)、[早期女孩图标](qa/icon-girl-1/README.md)。
- 存储与性能：[轻量化](qa/sonori-lite-1/README.md)、[性能兼容](qa/perf-compat-1/README.md)、[状态面板](qa/status-panel-1/README.md)。
- 来源与 hooks：[来源修复](qa/source-failures-alignment-grokbuild-20261013.md)、[原生 hooks](qa/hooks-1/README.md)。Claude 与 Gemini CLI 的历史接入记录不恢复已退役来源。
- 摘要与声音：[摘要及声音风格](qa/summary-voice-1/README.md)、[千问摘要](qa/summary-qwen38-cn-20261013.md)、[Grok 实播](qa/grok-live-20261012.md)、[本机启动](qa/grok-direct-launch-20261013.md)。
- 安装入口历史：[去重验收](qa/app-entry-dedup-20261013.md)。

### 整链实测记录（2026-10-15）

以下记录原先仅在交接页，保留原值与未验边界；不是本次文档清理的新验证。

2026-10-15 **Gemini 兜底实测与短摘要样例**：`--live-chain-acceptance` 新增仅本次运行生效的 `--inject-qwen-failure`（千问尝试在发请求前按 rejected 失败，不动钥匙串和设置），整链摘要改走生产路由 `SummaryRouting`。Helios 实跑（同一条 678 字真实 Codex 回报）：正常运行千问 83 字、Grok 16.1 秒；注入后 Gemini 接手 122 字、Grok 25.3 秒，均已播放。人耳听感未确认。

2026-10-15 **整链真实验收入口 `--live-chain-acceptance <回报文件>`**（`codex/live-chain-acceptance-1`）：隔离收件箱与偏好，只读 Sonori 钥匙串；先对千问、Gemini、Grok 各发一个最小请求，再把文件里的回报经千问摘要、Grok eve 合成并播放一次，结果写 `$TMPDIR/sonori-live-chain-<run>/result.json`，不记录 key。Helios 首跑（03:52 UTC+8，用最近一条真实 Codex 完成消息 678 字）：三家均可用；千问摘要 3.1 秒、Grok 合成 2.8 秒、音频 57.7 秒已播放，无钥匙串弹窗；人耳听感未确认。摘要偏长（约 300 字），未加长度约束。

### 性能与额度提醒的历史验收

以下原记录保留当时版本、测量值和未验范围，不据此推断当前版本性能或真实低额度播报已通过。

2026-10-15 **额度提醒 + 看板不做 + 0.4.0**（`codex/quota-alert-1`）：Codex 额度低于 10% 系统语音提醒一次（Cursor/Qwen/Gemini 无本机数据源，记未知）；mac-board.md 未做部分标「不做」；构建默认版本 0.4.0。`swift test` 124 项 0 失败、5 跳过（含新增 QuotaAlertTests 9 项）。真实低额度播报未触发验证。

2026-10-13 性能与声音：[#56](https://github.com/semantic-craft/sonori/pull/56) 修复真实数据（500+ 说话者）下阵容卡顿与空闲高 CPU（85% → 约 2%，打开阵容约 0.4 秒），旧积压按来源时间折叠进 7/30 天清理；[#58](https://github.com/semantic-craft/sonori/pull/58) 修复启动时沿用的 Codex 会话标题退回「项目 · 会话」、`<user_action>` 标题、平台详情页只列最近 30 个连接（数百行曾拖慢界面与自动化操作），并降低写盘/扫描时的瞬时内存。日语声音分配见 [VOICE-CAST](VOICE-CAST.md)。测量用 `--data-directory`（真实数据副本）与 `--open-lineup` / `--open-lineup-after`（只用于 QA）。
