# Sonori 交接

本文件是唯一当前进度入口。核对日期：2026-10-15；本轮验收基于 PR #124 后的主线，实测安装产物单独绑定二进制哈希。历史决定见 [DECISIONS](DECISIONS.md)，工程约束和命令见 [AGENTS](../AGENTS.md)，教训见 [LESSONS](../LESSONS.md)。

本轮真实 Grok 验收：九平台默认音色已配置，九来源均有真实新回报正文 `played`，包含 Grok Bot 中文到日语和 Yobiru 跨机投递；Grok Build 临时测试 Rex 后恢复停用。指定 10 条待播已清空，操作前后 2,000 条历史 ID 全保留；重播、正文暂停／恢复／跳过、重启配置与 Codex 离线静默补收已验。OpenCode 缺少本机 V2 插件，已通过现有安装器接好并完成 Leo 实播。集合字段换序不是配置丢失。另发现摘要成功断言和 Cursor／Grok Build 缺失时间问题。详见[本轮证据及未验范围](qa/grok-e2e-20261015/README.md)，不据此宣称 #9 全部通过。

2026-10-15 **摘要保真提示补丁（仅本地提交，未安装）**：用户提供的 Gemini 中文摘要将测试用途增强为成功结果；通用与日语提示明确区分用途和结果，更新生成缓存版本，不加词表拒收或额外模型调用。离线请求契约回归不代表真实模型质量已通过；用户另报日语链路保留未验收语义。独立分支 `codex/e2e-summary-faithfulness-20261015` 供 cherry-pick，不推送、不合并；Cursor 时间回退属于另一独立任务。见 [QA 与限制](qa/summary-faithfulness-20261015.md)。

2026-10-15 **Cursor / Grok Build 缺失来源时间修复（待 review）**：独立 clone、分支 `codex/e2e-cursor-time-20261015`，基于 main `9c2f367`。Cursor 无 timestamp、Grok Build UUIDv4 新答复明确记为来源时间未知，接收时间独立保存；修复保留、重启与最新回报选择，旧记录重读不冲突、不改写旧时间，身份算法不变。UUIDv4 回报正常解析后被即时清理的根因已由 fixture 复现。仅本地提交，不推送、合并或安装；fixture 回归及未验边界见 [QA](qa/e2e-cursor-time-20261015/README.md)。

2026-10-15 **未知时间轮询补齐（`dccdef6` 后的独立提交）**：初审指出活跃时间汇总仍用 occurredAt，未知回报在文件静止 10 分钟后错误降频。FileSourceMonitor 一行改用 orderingDate；真实 poll 调用的 fixture 回归先有 4 个失败、修后通过，相关 37 项测试全通过。LineupCatalog 标题排序不变；未安装、未跑真实来源，主流程集成后验收。见 [follow-up 证据](qa/e2e-cursor-time-20261015/README.md#轮询活跃窗口-follow-up)。

## 版本与交付

| 层次 | 已确认状态 | 边界 |
|---|---|---|
| GitHub 发布包 | v0.3.0，2026-10-13 发布；[发布说明](releases/v0.3.0.md) | 0.4.1 尚无 GitHub Release；已有下载包不等于 Developer ID 签名、公证或陌生用户验收完成 |
| 本机安装 | `~/Applications/Sonori.app` 为 0.4.1 (5) | 同版本号曾多次更新，以验收中的二进制哈希定位；不据版本号推断包含最新 main |
| 主线 | PR #118、#119、#120、#121、#122、#123 均已合并 | 合并、安装、真实来源验收和人耳确认分别记录 |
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

唯一开放功能工单为 [#9 SON-10](https://github.com/semantic-craft/sonori/issues/9)。按 [SON-10 矩阵](qa/son10-release-acceptance.md)和[本机补验](qa/son10-acceptance-live-20261013.md)补齐，不把局部成功提升为全项通过：

- 九来源真实正文链路、跨机 Yobiru 与 Codex App 离线补收已有本轮证据；真正断网／恢复不误播及其他来源离线行为仍待逐项验证。
- 至少两个 bot 的专属声音经用户听过并确认；Grok／韩语、中文 Grok 与 Edge [试听](qa/grok-edge-listening.md)、摘要与译文质量仍按证据逐项验收。不接 Fish Audio 的决定保留。
- VoiceOver 完整导航、纯键盘流程、系统字号、增强对比度／减弱动态效果，以及胶囊关闭与切换 Space。
- 首次独立安装及登录项：已有局部证据，注销后自动启动仍待补验；公开签名、公证和发行另行决定，不属于 #9 的公开发布承诺。
- 服务商遗留：MiMo ASR 的 HTTP 402、日语摘要范围偏差见[逐家结果](qa/providers-live-20261013.md)，不能因 PR 已合并勾选通过。

后续性能、队列满提示、来源／URL 边界按真实需求处理；历史审阅建议不自动成为已批准新里程碑。当前构建、隔离运行和安装入口统一见 [AGENTS](../AGENTS.md) 与 [INSTALL](INSTALL.md)，本页不重复签名或安装命令。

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
