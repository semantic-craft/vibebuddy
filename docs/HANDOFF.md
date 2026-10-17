# Sonori 交接

## 当前状态（2026-10-18 接续）

- 2026-10-18：已同步 #9、#135、#159–#161 的进度与证据边界；三张收尾票保持开放，#135 保持代码完成。继续 PR #162 首次开窗／内存驻留定位，原始候选 `c887126f…`、固定最初基线及 50/100/5 等门槛不变；短程同条件对照确实改善后才做一小时复验。暂不合并、不关闭 #9。最新历史结果仍是下文 10-17 失败记录，本轮尚无新性能通过结果。
- 性能 #135 的 #136–#142 七个子项均已合并；#139 由 PR #153 squash 为 `a150629`。#135 已关闭，表示实现完成，不代表真实常驻验收通过。#143 压缩 24 小时门禁维持 not planned，不恢复。
- 后续 #156 钥匙串读取卡死修复由 PR #157 合并为 `7a25301`；0.5.0 (6) 发布候选及说明已在 main（#154、#158），尚未打 tag 或发布 GitHub Release。正式 Release 仍为 v0.3.0。
- 2026-10-17 用户批准三张互不阻塞的收尾工单：[#159 健康统计](https://github.com/semantic-craft/sonori/issues/159)、[#160 冷区未读](https://github.com/semantic-craft/sonori/issues/160)、[#161 凭据保存／删除](https://github.com/semantic-craft/sonori/issues/161)。实现位于开放的 [PR #162](https://github.com/semantic-craft/sonori/pull/162)，已审查并补凭据并发修复；用户随后明确授权备份、更新本机与真实来源/服务/钥匙串验收，**不合并、不关闭 #9**。
- 本分支：健康统计与历史未读通过后台查询合并冷热区及待写状态，不提前提交两秒写入窗口；健康查询失败显示不可用。历史只有冷区未读时可全部标记，并等待后台结果、显示失败与重试。凭据保存／删除／回滚改为后台串行执行，系统尚未返回时不谎报失败或成功，超过 5 秒显示等待授权提示；阻止重复写入，缓存按最终结果更新。
- [离线与隔离 QA](qa/performance-closeout-20261017/README.md)保留原轮次；[本轮真实验收](qa/performance-live-20261017/README.md)已覆盖旧 JSON 副本迁移/重开、冷热全部已读副本、Sonori 原凭据读取及重启、八家语音固定合成、Gemini 摘要和四来源实时接收。Grok Eve 中文一段经用户确认听感。原轮次真实性能三项超限；用户随后授权定位与修复，代码 `09e0ae0` 已更新到日常安装，[本轮性能复验](qa/performance-fix-20261017/README.md)将轮询/主线程热点和启动内存开销分开记录。启动以来内存增长警告仍保留，未判完整常驻验收通过；真实保存/删除、完整 VoiceOver、其余人耳与能耗等仍留 #9。

### 已完成性能主线

| 工单 | 合并交付 | 验收边界 |
|---|---|---|
| #136 后台写入器 | #147 → `8752028` | 后台提交与 TSan 已有本机记录；hook 回执仍同步 flush |
| #137 SQLite | #150 → `0271889` | 增量写盘预算、迁移 fixture 已验；真实 v4 副本迁移/重开于 10-17 补验，66 条旧历史按既有日期规则清理，非全 ID 不变 |
| #138 冷热保留、分页 | #152 → `b8b9e20` | 保留与分页回归已验；冷区未读由本轮 #160 收尾 |
| #139 档案清理 | #153 → `a150629` | 三条件、查询失败保护有红绿记录；日常清理未验 |
| #140 活跃度轮询 | #151 → `c809c60` | 历史夹具每分钟指纹读取 490→200；唤醒约 30→31，不能称省电已验 |
| #141 运行健康 | #149 → `0988bd8` | 数据库与 WAL 字节已接；冷热行数由本轮 #159 收尾 |
| #142 会话复用 | #146 → `5b5ef4f` | 会话生命周期回归已验；真实连读及文本服务重开未验 |

### 接下来的顺序

1. 最新受验行为提交 `1ad13bd`，PR #162 未合并；按字节读取 Bot 消息、启动标题旁路无关事件、关窗卸载内容图并保留小状态。新增两条改前失败的回归，全量 499 项、10 条件跳过、0 失败，隔离原生 46/46。原候选冻结真实数据对照中首次开窗 127.11→138.52 MiB，关窗后 148.30→148.52 MiB，未证明整体改善。[最新 QA](qa/window-allocator-20261017/README.md)完成新包同进程 61.02 分钟：末点 107.39 MiB、内核峰值 137.33 MiB、原候选固定初始基线增长 67.69–67.89 MiB，50 MiB 仍失败；约 57 分钟 p95 55.1 ms、卡顿 1 次，全窗单核 1.90%。第 10–60 分钟净 -2.95 MiB，末 10 分钟 +5.14 MiB 含重开取数；活堆 +0.30 MiB、分配器碎片 40.4→46.0 MiB，不能宣称无泄漏。新增 2 条唯一真实回报，本小时起点 ID 缺失 0，原 10 条完整暂停、全 settings 与原声音配置一致。首次开窗和分配器驻留仍待定位，不合并、不关闭 #9。
2. 上一受验行为提交 `dd4e0a3`：在 `09e0ae0` 同名组显示名及 Bot 指纹热点修复上，补每次同步来源、启动头部和标题读取的 Foundation 生命周期边界。两项内存回归先红后绿，全量 497 项、10 条件跳过、0 失败，普通 release 打包和严格验签通过。
3. [原轮次](qa/performance-live-20261017/README.md#真实性能发现超限未判通过)约 1112 连接下 p95 600.6 ms、6 分钟卡顿 9 次、启动增长 94 MiB 的证据不改写。前一轮约 1125 真实连接、原生近 16 分钟 p95 74.8 ms、卡顿 0；暖机第 5–15 分钟 footprint 118.89→113.47 MiB。启动以来增长仍为 69.1 MiB，原生内存警告与三项联合检查仍失败。新旧窗口和持续增长分别以[性能修复 QA](qa/performance-fix-20261017/README.md)为准，不以短窗代替一小时常驻。 上一轮 `dd4e0a3` 已在 1126→1127 真实连接上完成 61.01 分钟同进程复验，新增 53 条真实回报，原 10 条队列仍完整暂停。58 分钟 p95 71.6 ms、卡顿 0；全窗占单核 3.69%。固定最初约 40.2–40.3 MiB 基线至末点仍增长约 91.8 MiB，内存门禁未通过，首次开窗相对原始候选也未证实改善；第 5–60 分钟净 +7.67 MiB，活堆约 26 分钟至复验后仅 +2.50 MiB。自然滚动窗口变绿不能抹去启动失败，详见[本轮内存 QA](qa/memory-startup-20261017/README.md)。
4. 其余按[手册](qa/performance-closeout-20261017/live-acceptance-plan.md)、[模板](qa/performance-closeout-20261017/live-acceptance-record-template.md)补真实凭据变更、VoiceOver/人工体验与自然常驻。原日常 10 条队列仍暂停且完整保留，新四来源样本只验接收，未消费旧积压来凑完整播报；不添加压缩 24 小时门禁。

本文件是唯一当前进度入口。2026-10-17 已授权更新日常安装到 **0.5.0 (6)**，二进制 SHA-256 `1ff9d2a890cf2d3387ac943854342620e9deb9c51adf07cbe06b69f785f9acc4`，固定 Apple Development 签名的普通包，无开发凭据加载配置；对应未合并 PR #162 的 `1ad13bd`。原 0.4.1 (5) 和前几轮 0.5.0 (6) 包、完整数据与偏好均留私有恢复备份，见真实与内存 QA。下方旧安装证据只对应其各自记录的构建。

本轮真实 Grok 验收：九平台默认音色已配置，九来源均有真实新回报正文 `played`，包含 Grok Bot 中文到日语和 Yobiru 跨机投递；Grok Build 临时测试 Rex 后恢复停用。指定 10 条待播已清空，操作前后 2,000 条历史 ID 全保留；重播、正文暂停／恢复／跳过、重启配置与 Codex 离线静默补收已验。OpenCode 缺少本机 V2 插件，已通过现有安装器接好并完成 Leo 实播。集合字段换序不是配置丢失。另发现摘要成功断言和 Cursor／Grok Build 缺失时间问题。详见[本轮证据及未验范围](qa/grok-e2e-20261015/README.md)，不据此宣称 #9 全部通过。

本轮代码补丁已随 PR #125 合并并更新本机安装：摘要提示区分测试用途与已证实结果，更新生成缓存；Cursor 无 timestamp 和 Grok Build UUIDv4 使用明确的未知来源时间，接收时间单独保留，衔接保留、重启、去重、最新回报与轮询活跃窗口，不改写旧历史或身份算法。分别见[摘要回归与线上未验边界](qa/summary-faithfulness-20261015.md)、[时间与轮询红绿回归](qa/e2e-cursor-time-20261015/README.md)。这些原回归记录保留当时未安装边界，安装后新证据见下。

集成代码 `b325d52` 已通过构建、打包、378 项测试（10 项既有 opt-in 跳过、0 失败）及 46 项隔离原生检查；规范与需求两轴复核无新增发现。打包注册清理警告及后续无残留检查均保留在[集成证据](qa/grok-e2e-20261015/README.md)。该轮为离线与隔离验证，安装后补验另记。

PR #125 两轴复审无新增发现、26 项相关回归通过，已 squash 为 `25e78d4` 并安装。OpenCode、Cursor 缺失时间、Grok Build UUIDv4 的真实新回报均 Grok 完整播放；Gemini 两个中文样本（含原反例同文）未虚构成功，Eve 正文完成。重启后受控记录和设置保持；Grok Build 恢复停用。升级正常补收触发既有 2,000 条历史上限，不声称所有升级前 ID 保留。见[安装后证据与剩余边界](qa/pr125-installed-acceptance/README.md)。

PR #126 修正一处证据文件名引用后已 squash 为 `9bb5c64`。#9 新补验：日语 Gemini 样本与 Ara 正文、Antigravity Altair 新实播、Grok Bot/Antigravity/Cursor App 离线静默补收，以及 Sonori 出站受限失败不换声／正常重开后新回报恢复播放均完成；设置保持、队列 0。键盘全流程和胶囊操作未通过，不冒充完成。详见[自动验收与人工清单](qa/son10-auto-20261016/README.md)。

## 版本与交付

| 层次 | 已确认状态 | 边界 |
|---|---|---|
| GitHub 发布包 | v0.3.0，2026-10-13 发布；[发布说明](releases/v0.3.0.md) | 0.5.0 为发布候选，尚无 GitHub Release；已有下载包不等于 Developer ID 签名、公证或陌生用户验收完成 |
| 本机安装 | `~/Applications/Sonori.app` 为 0.5.0 (6)，本轮哈希 `1ff9d2a8…` | 包含未合并 PR #162 候选；安装、主线合并、GitHub 发布分别记录 |
| 主线 | 性能 #135、0.5.0 候选及 #156 读取修复均已合并 | 合并、安装、真实来源验收和人耳确认分别记录 |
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

#135 实现已关闭，当前性能收尾为 #159–#161；队列满提示、来源／URL 边界按真实需求处理；历史审阅建议不自动成为已批准新里程碑。当前构建、隔离运行和安装入口统一见 [AGENTS](../AGENTS.md) 与 [INSTALL](INSTALL.md)，本页不重复签名或安装命令。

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
