# SON-02 身份与专属声音档案

Status: ready-for-agent
Execution: not-started
Blocked by: 01

## 范围

实现稳定身份、别名、音色持久化和来源绑定；显式音色优先，缺失或不兼容不得暗换。

## 验收

两个同名 agent 使用不同声音；改名及重启保留绑定；队列配置不串音。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。
