# SON-05 Yobiru 可选接入与配对

Status: merged into GitHub #9
Execution: implementation merged; cross-machine acceptance tracked in #9
Blocked by: 03

## 范围

增加不覆盖现有设置的接入流程；绑定已确认主机和 from_agent；保留原生事件 ID；遵守接收端提醒策略。

## 验收

真实跨机收报、重试去重、离线恢复、未知身份、静音策略通过；收到回报不执行其内容。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。

## 2026-10-12 实施

新增可选的本地只读 receipt 适配器及原生身份确认入口。按 receiver 位置、认证主机和 from_agent 隔离身份，保留原生 ID；拒绝身份不一致/未知接收 agent，不执行、发送、ack 或覆盖唤醒设置。now 才可自动入队；batch/none/已 ack 静默。支持首次、重启、睡眠及恢复后静默补收。

模拟新增、重复送达、专属声音及重启恢复使用隔离临时来源验证；真实跨机新投递与用户配对仍待验收，不能关闭整票。证据：[验收记录](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/yobiru-source-acceptance.md)。

本机已通过 UI 接入现有认证 receiver 的 grok 身份，6 条真实历史 receipt 静默入箱；原 receiver 及 ack 未改。无需本轮新增登录/远端配对；新的跨机投递尚未发生。
