# Antigravity CLI 已知终态接入修复 — 2026-10-15

用户要求排查 `AntigravitySource.Failure.unsupported`、修复后验证真实来源接入，保留配置和数据。基线为 PR #120 合并提交 `d585e6e`；本轮只有 Antigravity 终态分类变更，无数据迁移。

## 原因与回退测试

真实目录 375 个会话中，10 个会话确定性抛出 unsupported；它们的 executor reason 均为 8、terminalIndex 等于最后步骤、summary 已空闲。读取本机已安装 agy 可执行文件内的 protobuf EnumDescriptor，确认 7=EARLY_CONTINUE、8=TERMINAL_STEP_TYPE、9=TERMINAL_CUSTOM_HOOK、10=INJECTED_RESPONSE 是已定义值。旧白名单漏掉它们。

补齐已知值后按现有非答复终态返回空 batch，允许身份接入；仍只有 reason=4、DONE、无错误、无等待、summary idle、完整且无工具调用的最终答复才成为 Report。未知 reason=99 与身份替换仍拒绝。没有把新枚举视为完成证明。

- `swift test --filter testKnownNonCompletionReasonsAttachWithoutReports`：修前 7/8/9/10 共 4 个失败，修后通过；移除 fixture transcript，确保非答复终态不读取或伪造正文。
- `SONORI_ANTIGRAVITY_SCAN_ACCEPTANCE=1 swift test --filter testRealAntigravityDiscoveryHasNoUnsupportedSessions`：修前 10 个 unsupported，修后 0；333 个会话可读取完成答复。此 opt-in 仅输出统计，不记录身份、路径或正文。
- `swift test`：373 项，363 通过、10 跳过、0 失败。跳过包含真实来源与音频 opt-in；真实 Antigravity 扫描和新会话读取随后另行启用并通过。
- `bash scripts/build-app.sh`：通过；开发签名与 strict 验签通过。

## 正式 App 与真实来源

通过统一安装入口更新 `~/Applications/Sonori.app`，仍为 0.4.1 (5)，保留 Apple Development 身份。旧包备份标识 `5be8168479a34a23a344bbfe7a09dc09`。安装时 App 已退出，3 个收件箱/正文/偏好文件安装前后 SHA256 相同。安装可执行文件 SHA256：`006a740ffb6389a021835097a81e33ea1d2a16f5bd40e504e922041d0be01888`。

正式 App 自动接入原先受影响的 10 个会话，Antigravity 连接从 362 增至 372。随后使用本机真实 agy CLI 创建独立验收会话，禁止工具和文件读写，只生成两条无隐私标记答复：

1. 新会话自动发现并连接，`step:1` 首条答复历史接入一次。
2. 同一会话继续第二轮，`step:4` 新答复自动增量入箱一次。
3. 两条原生答复与 Sonori body store 保存内容逐字一致；真实 adapter opt-in 读取返回 1 条最新完成答复。
4. 退出重启正式 App 后仍为相同两条 report ID，连接保留，无重复入箱。
5. 正式界面 Antigravity CLI 显示「已连接」；自动朗读、里程碑策略、暂停、静音时段、来源偏好、文本服务配置与安装前一致，最终保持暂停。

## 验收边界

扫描另有 3 个 unreadable：独立只读副本核对为原生 steps 表 0 行，summary 存在，不具备可验证答复；本轮没有改写或删除它们，也没有掩盖此错误。真实新会话完成后再次扫描为 376 个会话、334 个完成答复，unsupported 为 0，仍只有这 3 个空会话 unreadable。

默认测试未运行其他真实来源与可听音频检查；本轮未重新验收 TTS 或人耳听感、Antigravity 桌面协议、未知未来终态。没有读取或输出凭据、真实 Codex/Cursor 来源文件。回归和诊断均不修改原生来源数据库；仅真实 CLI 自己生成验收会话。

## PR #122 合并前复审 — 2026-10-15

用户明确授权审阅、修复、验证通过后 squash 合并，保留其他任务改动。固定原提交 `7b21903` 相对最新 main `9da519d` 的三点差异，规范与需求两轴均无发现。同步主线 #121 时只有 HANDOFF/DECISIONS 的追加内容冲突，两边完整保留；VoiceDirectory 及其他主线代码无额外差异。

- 回退测试：没有新增缺陷或生产修复；原已知终态回归与未知拒绝测试在集成树重新通过。全量 378 项，368 通过、10 跳过、0 失败。
- `bash scripts/build-app.sh` 成功；隔离原生 PID 81046 为 46/46 passed、0 skipped，见 [报告](antigravity-122-review-native-smoke.json)。QA 进程已退出且生命周期临时包已回收。
- 本轮真实使用：显式只读扫描 376 个真实 Antigravity 会话，334 个完成答复、0 unsupported；3 个旧空会话仍 unreadable。原两轮正式 App 验收属于此前安装构建，未用它冒充本轮集成构建的端到端验收。
- 本轮没跑到：集成构建未安装，未重复真实新轮次生成、TTS 或人耳听感；默认其他来源/音频 opt-in 仍跳过。生产数据与配置不变，主工作区 AGENTS.md 的已有改动保留。
