# SON-04 Codex、Antigravity 与 Bot 回报接入

Status: superseded by SPEC-ui-v1 M5 → GitHub #6 (closed 2026-10-12)
Execution: completed via M5; later sources tracked in HANDOFF
Blocked by: 03

## 范围

从现有解析器抽取只读回报适配器；状态未知不推断完成；提供首次基线与兼容性诊断。

## 验收

每个来源用真实新回报验收；用户输入、思考过程不进入播报；失效来源可诊断且不污染其他来源。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。

## 2026-10-12 实施记录

Codex 已实现按用户选择的 JSONL 会话只读观察；仅 task_started + task_complete + 原生 turn_id，忽略进度及用户输入。真实既有会话 6 条回报入箱、去重与重启通过；实时新追加与断线补收使用明确标记的测试记录验证。真实新轮次自动收报尚待下一次来源回报；Antigravity 与 Bot 未开始，不报整票完成。

证据：[本机闭环验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/native-app-loop.md)。

## 新回报与多来源续接

Codex 上一条真实新回报已自动入箱/入队，仅一次；恢复后播放完成，Reed 专属重播及原生重启恢复通过。新增 Antigravity CLI 原生终态+空闲校验及 Bot 直接会话缓存适配；真实数据分别 1 条、122 条静默入箱。源文件只读，未读取认证凭据。测试覆盖旧连接迁移和应用睡眠静默补收。

整票仍为 in-progress：Antigravity/Bot 的新实时事件与播报、Antigravity 桌面来源尚待验证/实施。记录：[续接验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/source-app-continuation.md)。

## 多来源模拟验收

用户明确允许虚拟生成回报。新增独立的 Antigravity SQLite/全文、Bot 缓存和 Yobiru receipt 测试来源，通过 AppModel 实际轮询验证新回报入箱、原生 ID 重试去重、按身份保留音色、重启恢复与离线静默。原始来源不写入测试数据。真实 Antigravity/Bot 新事件仍单列待验收。见 [模拟与 Yobiru 记录](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/yobiru-source-acceptance.md)。

随后自然收到两条真实 Bot 新回报并自动用 Tingting 播完，正文比对、单份入箱及未读保留已记录。真实缓存重读/重启去重通过；真实 Antigravity 新事件仍待验收。
