# SON-03 回报收件箱与持久去重

Status: ready-for-agent
Execution: not-started
Blocked by: 02

## 范围

原文、摘要、已读和播放状态分别保存；可靠落盘后确认接收；保留来源 ID 和账号隔离。

## 验收

重复、冲突、崩溃重启、账号切换、离线补收不误播；无共享 ID 不跨渠道误合并。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。
