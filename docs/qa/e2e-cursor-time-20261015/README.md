# Cursor / Grok Build 缺失来源时间修复 · 2026-10-15

基线为 main `9c2f367`，分支 `codex/e2e-cursor-time-20261015`，工作目录为同名独立 clone。按用户“有问题就修”的授权进行独立子任务修复，主验收随后补充 Grok Build UUIDv4 同类问题；子任务交主流程集成，本身未推送、合并或安装。没有读取真实来源配置、转录、凭据或真实收件箱。本目录只保存本轮 fixture 验收，不将之前 E2E 或 ZCode 播放结果当成本补丁的验证。

## 原因与行为

`CursorSource.read` 原先把文件创建时间传入 parse，末条 assistant 没有可解析的 timestamp 就回退到创建日。恢复旧会话后的新答复因此带旧时间；不能由该时间推断它是旧答复重放。

- 新回报有可解析 timestamp 时保留原值；缺失或无法解析时 `occurredAt` 用既有零值，`sourceTimeUnknown=true`。现有详情页继续显示“来源时间未提供”。
- `receivedAt` 单独保存本次读取的 now。仅 AppModel 最新回报通过 `orderingDate` 在未知时使用接收时间，发生时间字段保持未知。不修改标题排序和轮询活跃度。
- 明确未知的时间不触发旧零日期清理，重启不把接收时间折叠为零；仍按接收时间执行原有保留期限和数量上限。
- 不改变 nativeID、正文哈希或稳定身份，不批量改写旧记录。同一个旧 Cursor 回报重读为未知时间时保留旧值，既有已读、播放、接收时间均不刷新；不同正文或已知时间冲突仍拒绝。
- hook 与文件入口共享规范转录时间时，也传递未知标记，避免 hook 记录被清理。
- Grok Build UUIDv4 无嵌入时间，原解析返回零后被正常 retention 立即淘汰；新增一行未知标记复用同一处理。测试使用随机 UUIDv4，不保存用户真实会话 ID。UUIDv7 的原会话时间口径不变，不把会话创建时间重新宣称为精确答复时间。

## 回归证据

1. [red.txt](red.txt)：原实现上，临时 `.cursor/projects/.../agent-transcripts/...` 文件先写旧答复、设旧创建日，再追加新答复。新答复仍使用创建日且忽略注入的接收时间，两个断言失败；[green-parser.txt](green-parser.txt) 修后通过。fixture 位于随机系统临时目录，结束删除。
2. [red-storage.txt](red-storage.txt)：解析修正后、收件箱衔接前，3 个测试中 2 个失败（共 5 个失败断言/异常）：未知历史重启折叠到零并被删，后续重读重新入箱；旧时间回报重读抛 conflict。已知/无效 timestamp 检查通过。[green-core.txt](green-core.txt) 保留相关 Core 回归通过记录。
3. [red-latest.txt](red-latest.txt)：来源与存储修正后，阵容仍选择旧回报，会话/平台汇总及日期共 5 个断言失败；最终完整测试包含修后的通过结果。
4. [red-grok-v4.txt](red-grok-v4.txt)：UUIDv4 fixture 已解析出一条 assistant/string 正文，但正常 retention 入箱后为零，未知标记/记录数/取回记录共 3 个断言失败。修后一项测试覆盖历史与实时两个入口状态、落盘重启、同条去重、第二条独立答复及 31 天过期清理；UUIDv7 原有精确数值断言继续保留。

## 最终检查

- `swift test`：退出 0；XCTest Core 176 项（4 跳过）、App 150 项（6 跳过），Swift Testing Audio 55 项、App 3 项，共 **374 通过、10 跳过、0 失败**。完整结果见 [tests.txt](tests.txt)。这是包含 UUIDv4 修复、撤回两处非必要排序/活跃度改动后的最终源码。
- 跳过项为既有 opt-in 真实 Antigravity/Codex/Bot/Yobiru 来源及原生音频检查；未将跳过计为通过。
- `git diff --check` 与本目录证据链接存在性检查通过。测试完成 Debug 编译；没有打包、启动或安装 App，本轮不涉及分发资源。
- [source-sha256.txt](source-sha256.txt) 固定本轮修改的源码和测试文件，文档提交不另作运行证据。

## 边界

未在真实环境验证：没有启动 App、操作 UI、真实 Cursor/Grok Build CLI、真实 hook 或在线语音。未安装，因此不宣称已修复日常 0.4.1(5) 的真实 E2E。

既有创建时间记录不回填也不改成未知，避免无法区分真正来源时间与旧回退值时破坏历史。发生时间格式支持仍限既有 ISO8601 字符串，其他值明确未知。本补丁未改变 Cursor 静止期/turn_ended 门禁或状态文案。

新增字段向旧数据兼容，但旧二进制不认识未知标记，仍可能清理零时间回报；没有验证降级到旧二进制保留新增未知回报，不将旧版回读能力作为本次承诺。

## 轮询活跃窗口 follow-up

基线为 `dccdef6`。用户初审指出，FileSourceMonitor.latestReportDate 仍取 occurredAt；未知时间回报失去六小时活跃窗口，文件静止十分钟后错误降频。此次只改该汇总的一行输入为 orderingDate，不改阈值、标题排序、持久格式或数据迁移。

- [poll-red.txt](poll-red.txt)：新增 `testCursorUnknownTimeKeepsPollingWithinSixHoursAfterTenMinutesQuiet` 在修复前有 4 个失败：不按每次 poll 检查、第二条回报未及时入箱、未排队、非实时。使用临时转录和真实 `poll(now:)`，每三秒推进虚拟时间超过十分钟，避免直接跳时导致离线恢复掩盖问题。
- [poll-green.txt](poll-green.txt)：修后该回归通过，并验证六小时过后仍会降频、满一分钟继续检查。相关 SourceSettings、SourceMonitor、CursorTime、CursorSource、GrokBuildSource、PlatformSpeakerLatestReport 共 **37 通过、0 跳过、0 失败**，退出 0。
- `git diff --check` 通过；[poll-source-sha256.txt](poll-source-sha256.txt) 固定本次改动的源码/测试。前述 374/10 为父提交的全量结果，本次没有冒充重跑全量。
- 真实使用情况：未在真实环境验证。未读真实配置/转录，未启动 UI、音频或安装；跨补丁集成由主流程另验。仅本地独立提交，不推送、合并；LineupCatalog 无改动。
