# SONORI-PERF-COMPAT-1

基线 main `51ad6dee7a535ca49d17d8221a876a44c44db18c`（PR #83 已合并）。分支 `codex/sonori-perf-compat-1`。来源：入口核实并转达用户 2026-10-14 03:05:45 的性能、兼容及吸收 VibeBuddy 优点目标，tracked request `2cdcd261694b55ad`。仅合成数据；交付 PR，不合并、不替换安装。真实 inbox 专项仍不执行。

## 本批行为

- 已建立基线的连接在一次后台任务里批量读取指纹，保持 3 秒监控、闲置连接 60 秒检查、首次/恢复静默、开关 generation 检查。未改适配器的文件形状、身份或外部协议。
- 首次接入和轮询读取的一批回报使用一个原子收件事务：按 ID 建索引、去重、校验冲突，一次发布/持久化/裁剪。冲突整批失败，不留下已提交半批；重试不会覆盖原证据。旧单条 API 委托到同一实现。队列仍最多 10 条，历史保持静默。
- 会话头缓存硬上限 1024、尾读游标硬上限 1024、拖拽 token 缓存硬上限 2048；淘汰只影响可重算数据。监控字典在每分钟生命周期清理时删除已脱离连接的项，发现重试字典随当前候选集轮换。保存的断开记录、身份、来源开关和每 Bot 选择不作缓存淘汰。
- 来源错误仍显示在 UI；同错误类型的系统日志最多每分钟一条，限流字典最多 32 类。没有新增日志文件或后台清理进程。

## VibeBuddy 对照与取舍

只读本机 `iOS-vibebuddy` 源码，源提交 `2c2972d79be1f76926891f24c1e0ce5c1dca0841`；以下是与当前目标相关的实用能力盘点，不是整个产品所有功能的穷举。没有复制其源码，沿用 Sonori 当前模块。

| VibeBuddy 能力与源码 | Sonori 状态／本批决定 | 依据 |
| --- | --- | --- |
| `DirectoryEventStream.swift` 的 FSEvents 唤起与补扫 | 不切换，保留轮询 | 未做 FSEvents 同条件 A/B；现有批量指纹已降低 CPU，内核唤醒无明确改善，不用逻辑循环数代替唤醒 |
| `HandoffScanner.swift` 随活动目录移除缓存、`ContentPresentationService.swift` 有界缓存 | 吸收生命周期清理思路，补足原来无上限的会话/token 缓存 | 消除长期运行随已消失会话累积的内存项；摘要缓存上一批已有 64 条／3 在途 |
| `LifecycleJournal.swift` 容量和时间裁剪 | 保留 Sonori 自身 30 天／2000 条及正文版本轮转，新增 2 万条压力门禁 | 不再增加第二份账本；置顶豁免保留，因而不能声称所有用户历史严格只有 2000 条 |
| `GrokBotCacheMonitor.swift` 直接会话与回报收件 | 吸收批量处理和端到端验收；不吸收账号 secrets 读取／自动切换 | Sonori 固定用户选定缓存范围，两个 Bot 的 ID、各自音色、native replica 结构贯穿测试 |
| `SessionStore.swift` / `TranscriptReader.swift` 有界尾读 | 现有 Sonori 尾读已具备，补多波次、大于尾窗口的持续追加压力证据 | 10 波、Codex 和 Bot 共 2 万条，无缺失；不把首轮历史尾窗当全文导入 |
| `CompletionSummaryHTTP.swift` / `ContentPresentationService.swift` 汇报编辑、风格及请求合并 | PR #83 已吸收，本批只回归 | 避免重建上一批功能；保留语言、事实与 900 字边界 |
| `WorkspaceChangesReader.swift` 工作区变更、`TokenConsumptionScan.swift` token 消耗 | 不吸收 | 当前目标是收件播报性能和兼容，扩展成代码仪表盘需新增读取范围和产品界面 |
| `CodexAppServerClient.swift` / `GrokACPClient.swift`、`ApprovalRegistry.swift` 主动操作及审批 | 不吸收 | Sonori 的回报读取契约不授权执行任务、处理权限或改变来源格式 |
| 手机推送／远程任务、12 秒自动摘要与 notice ledger | 不吸收 | 不在本批目标内；后两项明确禁止。也未改名或删除旧 VibeBuddy |

## 长期增长审计

| 对象 | 界限／轮转 | 验证 |
| --- | --- | --- |
| 生产日志 | OSLog 交给 macOS 管理存储；新增按错误类型 60 秒限流 | 20,000 次重复错误只放行首条，60 秒后可重报；第 33 类拒绝直到窗口过期 |
| App 自建追加日志 | 无；`--open-lineup` 仅 stderr 单次诊断，验收文件仅隔离运行产生 | 源码检查写入点，未新增日志文件；不删除其他进程或旧验收证据 |
| inbox 正文 | 提交新 manifest 后删旧正文版本，通常 1 代 | 20 波真实文件写入每波核对 1 代；冲突原子回滚、原文保留 |
| 历史／队列 | 非置顶 30 天/2000 条；待播 10 条；置顶是用户明确豁免 | 原有保留/队列回归及 2 万条测试；不擅自裁剪保存的用户选择 |
| 摘要／Edge token | 摘要 64 条、TTL 900/15 秒、3 在途；Edge 单个缓存项 | 本轮全量测试回归；无磁盘音频缓存 |
| 会话／尾读／拖拽 token | 1024 / 1024 / 2048 硬条目界限 | 20,000 次插入验证硬上限、淘汰后同一身份生成相同 token |
| 监控观察／发现重试 | 与当前连接／候选集合一同移除 | 已断开状态清理回归；不是无限保存历史路径 |

## 性能口径与数字

Helios，Apple M5 Pro，macOS 27.0.1，Swift debug XCTest。所有输入均由测试在临时目录生成，不读取真实 home 来源。早期探针发现不能把 Mach tick 当作纳秒，已丢弃该口径并在改生产代码前重测基线。CPU 是 `getrusage(RUSAGE_SELF)` 的 user+system 秒；百分比以一个 CPU 核为 100%。唤醒是 `proc_pid_rusage(RUSAGE_INFO_V4)` 的 `ri_interrupt_wkups` 与 `ri_pkg_idle_wkups` 差值，不是 poll 次数、任务切换次数或整个系统从睡眠唤醒的次数。字段与内核映射见 [Apple XNU fill_task_rusage](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/kern/bsd_kern.c)。

同一测试在改生产代码前／最终代码独立复测：300 个合成文件、30 次 poll、每次间隔 100 ms，预热/首次基线读取排除。刻意加速的微基准，不代表 App 3 秒实际调度下的常驻百分比。

| 指标 | main 基线 | 最终代码 |
| --- | ---: | ---: |
| CPU 秒 | 0.508961 | 0.155217 |
| 测量墙钟秒 | 3.612124 | 3.259304 |
| 单核 CPU 百分比 | 14.09% | 4.76% |
| poll p95 | 19.72 ms | 5.49 ms |
| 进程中断唤醒 | 30 | 30 |
| package idle 唤醒 | 0 | 0 |
| 正文 reader 调用总数（含预热） | 300 | 300 |

原始字段见 [基线](baseline.json)、[最终独立复测](candidate-final.json)；[首版候选](candidate-first.json) 也保留。CPU 时间该次减少约 69.5%；唤醒没有改善，FSEvents 未采用。首版/全量/最终复测 CPU 为 0.164/0.154/0.155 秒，中断唤醒 29/33/30，说明小幅唤醒差属于波动，不作为收益。最终全量测试的 RSS 受之前用例影响，不用于跨用例内存改善结论。没有真实 inbox 或 5 分钟常驻 CPU/RSS 测试。

## 回归与门禁

运行 `bash scripts/check-performance.sh`（只用本地 fixture）。门禁包含：300 文件/30 polls CPU <1 秒、poll p95 <100 ms；2 万条收件 <20 秒、累计写入 <40 MB、只保留最新 2000 条、每批仅一次正文提交；2 万条物理文件追加/适配器读 <20 秒、零缺失。超阈值 XCTest 非零退出；未放宽断言。

Grok Bot 两个直接会话，各连续三次 native replica 更新，经真实适配器→原子收件→模拟日语摘要→模拟 TTS→模拟播放完成。核对 6 条 played、摘要存在、Eve/Ara 各自对应正确 Bot、来源前缀和重载后选择/账号范围保留。已有 Grok Build 未启用不扫描/不读、启用后才接收，以及 Codex/Cursor/Antigravity/Yobiru fixtures 全量回归。仓库没有独立名为 grab 的模块，本轮沿用这些既有来源契约；没有做外部真实 grab 验收。

测试初轮暴露验收夹具同时创建两个播放器、以及 legacy `alwaysRead` 会强制不摘要；已改为一个有效播放所有者和当前 `.all` 公告设置，保留原来的六条完成/摘要/音色断言。未修改真实播放策略来迎合测试。

最终 `swift test`：283 项，275 通过、8 项显式 opt-in 跳过、0 失败；设计和差异检查通过。release 构建、ad-hoc 签名与严格验签通过。隔离 PID 54344 [UI 48/48 通过、0 跳过](smoke-54344.json)，CUA 确认实际隔离阵容窗口并退出实例。构建时 LaunchServices 注销曾返回 -10814，验收退出后重试清理成功；未替换用户 App。详见 [测试摘要](test-results.txt)。未运行：真实模型/账号/音频听感、真实来源、FSEvents 对照、真实收件箱性能专项。
