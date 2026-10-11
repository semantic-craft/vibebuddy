# SON-05 Yobiru 可选接入与配对

Status: ready-for-agent
Execution: not-started
Blocked by: 03

## 范围

增加不覆盖现有设置的接入流程；绑定已确认主机和 from_agent；保留原生事件 ID；遵守接收端提醒策略。

## 验收

真实跨机收报、重试去重、离线恢复、未知身份、静音策略通过；收到回报不执行其内容。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。
