# SON-06 三栏窗口、声音面板与收件箱交互

Status: superseded by SPEC-ui-v1 M1–M2 (PR #2, #3)
Execution: completed via UI S1–S11
Blocked by: 02,03

## 范围

按 Spec 实现空白引导、agent 列表、搜索筛选、详情、声音选择与试听；窄窗和键盘可用。

## 验收

原生界面走完连接、选音色、试听、收报、阅读；VoiceOver 标签可辨；示例与真实数据分开。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。

## 2026-10-12 实施记录

原生三栏、搜索/筛选、原文详情、独立已读操作、系统声音面板、试听、接入与设置已接线。真实窗口完成接入、改名、排队及暂停恢复。音色搜索/收藏、云端 VoicePicker 接线、窄窗与完整 VoiceOver 验收仍待完成。

证据：[本机闭环验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/native-app-loop.md)。

已新增 Antigravity CLI 与 Bot 缓存原生选择入口，真实窗口完成两种来源接入；历史补收保持静默。专属音色面板真实设置 Reed 并重播通过，见[续接验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/source-app-continuation.md)。
