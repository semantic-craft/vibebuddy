# Sonori 交接

## 当前状态（2026-10-18，#166 决策）

- **内存验收口径：** 本版不再把“相对固定启动基线一小时增长 ≤50 MiB”作为硬发布门槛；App 内 [#141](https://github.com/semantic-craft/sonori/issues/141) 的 50 MiB 运行健康告警与原始数据继续保留。此前 [61.02 分钟原生测量](https://github.com/semantic-craft/sonori/blob/4d2587313141b32bb22450b8139e2d075243e3e8/docs/qa/window-allocator-20261017/README.md)相对原始约 39.5–39.7 MiB 基线增长 **67.69–67.89 MiB**，按旧固定基线判据失败，不能改写为通过。末点 107.39 MiB、内核峰值 137.33 MiB；第 10–60 分钟净 -2.95 MiB、末 10 分钟 +5.14 MiB（含重开取数），两个活堆样本 +0.30 MiB。首次使用驻留是真实成本；这些数值不证明零泄漏，也没有把框架缓存、分配器碎片和测量扰动完全分开。发布时结合首次使用成本、暖机后趋势、峰值和用户可感知故障作风险判断；不另设任意替代数字，发现新的持续增长或内存压力证据再定向修复。[决策](DECISIONS.md)、[工单 #166](https://github.com/semantic-craft/sonori/issues/166)。
- **下一步：** #164（#159–#161）与 #165 已合并，PR #162 已关闭不合并；[#167](https://github.com/semantic-craft/sonori/issues/167) 如需保留其中个别来源读取修复，另开小 PR。[#168](https://github.com/semantic-craft/sonori/issues/168) 补阵容与设置 VoiceOver 实际导航。[#9](https://github.com/semantic-craft/sonori/issues/9) 的真实凭据、断网补收和两位 bot 人耳听感仍待完成。没有新实质性候选时不再跑一小时或重启已停止的窗口微调。

## 2026-10-18 交付拆分（#164，已合并）

- 性能 #135 的 #136–#142 七个子项均已合并；#139 由 PR #153 squash 为 `a150629`。#135 已关闭，表示实现完成，不代表真实常驻验收通过。#143 压缩 24 小时门禁维持 not planned，不恢复。
- 后续 #156 钥匙串读取卡死修复由 PR #157 合并为 `7a25301`；0.5.0 (6) 发布候选及说明已在 main（#154、#158），尚未打 tag 或发布 GitHub Release。正式 Release 仍为 v0.3.0。
- 2026-10-18 从 PR #162 抽出独立 closeout 分支，并以本 PR 交付：[#159 健康统计](https://github.com/semantic-craft/sonori/issues/159)、[#160 冷区未读](https://github.com/semantic-craft/sonori/issues/160)、[#161 凭据保存／删除](https://github.com/semantic-craft/sonori/issues/161)。本 PR 只交付这三票、历史键盘修复和凭据并发修复；**不合并、不安装、不做真实环境验收**。
- 本 PR：健康统计与历史未读通过后台查询合并冷热区及待写状态，不提前提交两秒写入窗口；健康查询失败显示不可用。历史只有冷区未读时可全部标记，并等待后台结果、显示失败与重试。凭据保存／删除／回滚改为后台串行执行，系统尚未返回时不谎报失败或成功，超过 5 秒显示等待授权提示；阻止重复写入，缓存按最终结果更新。历史 ⇧⌘H 快捷键打开后把焦点送入搜索，筛选、清空、选择正文和 Escape 有外部逐键记录。
- #161 的真实钥匙串保存／删除／拒绝／取消／等待及旧 ACL 路径仍留给 #9；本 PR 只使用内存凭据、阻塞替身和隔离实例。
- PR #162 保留窗口与内存调查：较早安装候选的固定启动基线增长为 67.69–67.89 MiB，超过 50 MiB；当前 HEAD 没有新的一小时结果，不能判通过。基线、阈值和固定启动判读均不变。
- 验证和未覆盖项见 [closeout QA](qa/performance-closeout-20261017/README.md) 与 [键盘／凭据 QA](qa/review-keyboard-20261018/README.md)。平台设置页的键盘焦点问题另行修复，不并入本 PR 的验收结论。

### 已完成性能主线

| 工单 | 合并交付 | 验收边界 |
|---|---|---|
| #136 后台写入器 | #147 → `8752028` | 后台提交与 TSan 已有本机记录；hook 回执仍同步 flush |
| #137 SQLite | #150 → `0271889` | 增量写盘预算、迁移 fixture 已验；真实旧数据升级未验 |
| #138 冷热保留、分页 | #152 → `b8b9e20` | 保留与分页回归已验；冷区未读由本轮 #160 收尾 |
| #139 档案清理 | #153 → `a150629` | 三条件、查询失败保护有红绿记录；日常清理未验 |
| #140 活跃度轮询 | #151 → `c809c60` | 历史夹具每分钟指纹读取 490→200；唤醒约 30→31，不能称省电已验 |
| #141 运行健康 | #149 → `0988bd8` | 数据库与 WAL 字节已接；冷热行数由本轮 #159 收尾 |
| #142 会话复用 | #146 → `5b5ef4f` | 会话生命周期回归已验；真实连读及文本服务重开未验 |

### 接下来的顺序

1. 审阅并合并本 closeout PR；合并前保持演示、隔离和真实环境三层证据分开。
2. #161 真实钥匙串、VoiceOver、听感、胶囊／Space 和安装相关项按 #9 集中验收。
3. #162 的内存／窗口改动不随本 PR 合并；只有新的可定位持有链、可重复增长或用户可感知伤害才重开修复，并在候选改变后按原一小时协议复验。

本文件是唯一当前进度入口。2026-10-17 日常安装为 0.5.0 (6)，二进制 SHA-256 `1ff9d2a890cf2d3387ac943854342620e9deb9c51adf07cbe06b69f785f9acc4`，构建自 PR #162 候选 `1ad13bd`；窗口与内存改动不属于本 PR，本 closeout PR 未安装。下方旧安装证据只对应其各自记录的构建。

本轮真实 Grok 验收：九平台默认音色已配置，九来源均有真实新回报正文 `played`，包含 Grok Bot 中文到日语和 Yobiru 跨机投递；Grok Build 临时测试 Rex 后恢复停用。指定 10 条待播已清空，操作前后 2,000 条历史 ID 全保留；重播、正文暂停／恢复／跳过、重启配置与 Codex 离线静默补收已验。OpenCode 缺少本机 V2 插件，已通过现有安装器接好并完成 Leo 实播。集合字段换序不是配置丢失。另发现摘要成功断言和 Cursor／Grok Build 缺失时间问题。详见[本轮证据及未验范围](qa/grok-e2e-20261015/README.md)，不据此宣称 #9 全部通过。

本轮代码补丁已随 PR #125 合并并更新本机安装：摘要提示区分测试用途与已证实结果，更新生成缓存；Cursor 无 timestamp 和 Grok Build UUIDv4 使用明确的未知来源时间，接收时间单独保留，衔接保留、重启、去重、最新回报与轮询活跃窗口，不改写旧历史或身份算法。分别见[摘要回归与线上未验边界](qa/summary-faithfulness-20261015.md)、[时间与轮询红绿回归](qa/e2e-cursor-time-20261015/README.md)。这些原回归记录保留当时未安装边界，安装后新证据见下。

集成代码 `b325d52` 已通过构建、打包、378 项测试（10 项既有 opt-in 跳过、0 失败）及 46 项隔离原生检查；规范与需求两轴复核无新增发现。打包注册清理警告及后续无残留检查均保留在[集成证据](qa/grok-e2e-20261015/README.md)。该轮为离线与隔离验证，安装后补验另记。

PR #125 两轴复审无新增发现、26 项相关回归通过，已 squash 为 `25e78d4` 并安装。OpenCode、Cursor 缺失时间、Grok Build UUIDv4 的真实新回报均 Grok 完整播放；Gemini 两个中文样本（含原反例同文）未虚构成功，Eve 正文完成。重启后受控记录和设置保持；Grok Build 恢复停用。升级正常补收触发既有 2,000 条历史上限，不声称所有升级前 ID 保留。见[安装后证据与剩余边界](qa/pr125-installed-acceptance/README.md)。

PR #126 修正一处证据文件名引用后已 squash 为 `9bb5c64`。#9 新补验：日语 Gemini 样本与 Ara 正文、Antigravity Altair 新实播、Grok Bot/Antigravity/Cursor App 离线静默补收，以及 Sonori 出站受限失败不换声／正常重开后新回报恢复播放均完成；设置保持、队列 0。键盘全流程和胶囊操作未通过，不冒充完成。详见[自动验收与人工清单](qa/son10-auto-20261016/README.md)。

## 版本与交付

| 层次 | 已确认状态 | 边界 |
|---|---|---|
| GitHub 发布包 | v0.3.0，2026-10-13 发布；[发布说明](releases/v0.3.0.md) | 0.5.0 为发布候选，尚无 GitHub Release；已有下载包不等于 Developer ID 签名、公证或陌生用户验收完成 |
| 本机安装 | `~/Applications/Sonori.app` 为 0.5.0 (6)，二进制 SHA-256 `1ff9d2a890cf2d3387ac943854342620e9deb9c51adf07cbe06b69f785f9acc4`，构建自 PR #162 候选 `1ad13bd` | 同版本号曾多次更新；该安装不包含本 closeout PR（拆分后未重新安装）；不据版本号推断包含最新 main |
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
- VoiceOver 完整导航、历史主路径之外的设置／播放控件、系统字号、增强对比度／减弱动态效果，以及胶囊关闭与切换 Space。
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
