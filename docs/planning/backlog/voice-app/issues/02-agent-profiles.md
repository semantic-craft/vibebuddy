# SON-02 身份与专属声音档案

Status: done (PR #1)
Execution: completed
Blocked by: 01

## 范围

实现稳定身份、别名、音色持久化和来源绑定；显式音色优先，缺失或不兼容不得暗换。

## 验收

两个同名 agent 使用不同声音；改名及重启保留绑定；队列配置不串音。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。

## 2026-10-12 实施记录

稳定来源/范围/原生 ID、独立昵称及系统声音持久化已完成。同名隔离、改名重启、队列快照及当前配置重播通过测试；原生窗口改名后绑定保留。云端声音编辑与跨来源映射分别随 SON-06/09、SON-05 扩展。

证据：[本机闭环验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/native-app-loop.md)。
