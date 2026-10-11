# SON-08 可选摘要与语言处理

Status: ready-for-agent
Execution: not-started
Blocked by: 02,03

## 范围

从 CompletionSummary 中抽取文本处理服务，去掉开发会话上下文；未配置时保留原文；选择供应商才发送文本。

## 验收

摘要与原文可对照；失败不捏造摘要；语言及声音兼容性清楚；模型服务独立于语音供应商。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。
