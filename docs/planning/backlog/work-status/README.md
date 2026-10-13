# 工作状态面板首版工单

[唯一规格](SPEC.md) · [术语](../../../../GLOSSARY.md) · [项目工单入口](../README.md)

方案于 2026-10-14 获用户确认；本轮仅文档，所有实施等待明确授权。WS 编号为本地 Markdown 工单，不冒充 GitHub issue；实现前按当时项目流程建立远端映射，不擅自关闭旧 SON 工单。

## 实现顺序

WS-01 → WS-02 → WS-03 → WS-04 → WS-05 → WS-06 → WS-07。
先证明来源可观测且预算有界，再实现状态与存储，随后接提醒和 UI，最后做压力恢复与真实闭环。后票不得绕过前票的验收门槛；首版不以只有漂亮面板或 fixture 通过作为完成。

| ID | 内容 | 依赖 | 状态 | 执行条件 |
|---|---|---|---|---|
| WS-01 | [来源能力与性能预算](issues/01-source-budget.md) | 无 | open | awaiting-explicit-execute |
| WS-02 | [会话状态、来源证据与事项身份](issues/02-state-evidence.md) | WS-01 | open | awaiting-explicit-execute |
| WS-03 | [有界持久化、增量读取与恢复](issues/03-bounded-store.md) | WS-02 | open | awaiting-explicit-execute |
| WS-04 | [待处理事项、勿扰与统一提醒](issues/04-attention.md) | WS-03 | open | awaiting-explicit-execute |
| WS-05 | [原生工作状态面板与现场入口](issues/05-panel.md) | WS-04 | open | awaiting-explicit-execute |
| WS-06 | [突发、长期运行与崩溃恢复验收](issues/06-performance.md) | WS-05 | open | awaiting-explicit-execute |
| WS-07 | [首版闭环与早晨／离开返回验收](issues/07-end-to-end.md) | WS-06 | open | awaiting-explicit-execute |
