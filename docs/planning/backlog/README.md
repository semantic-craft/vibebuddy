# Sonori 历史票据索引

本目录保留原始范围、依赖与验收标准，不再维护第二份执行状态。当前进度和剩余验收统一见 [HANDOFF](../../HANDOFF.md)，产品取舍见 [DECISIONS](../../DECISIONS.md)。2026-10-16 核对时，本目录票据中仅 [#9 SON-10](https://github.com/semantic-craft/sonori/issues/9) 仍开放（另有性能规格 #135 及子项 #136–#143，不属于本目录）；旧规格中的状态描述不代表当前未完成工作。

[产品 Spec](voice-app/PRD.md)与 [UI v1 Spec](voice-app/SPEC-ui-v1.md)保留设计依据；实现及验收以对应提交、PR 和 QA 记录为准。

| ID | 原始范围 | 原始依赖 |
|---|---|---|
| SON-01 | [独立项目与声音模块移植](voice-app/issues/01-project-audio-port.md) | 无 |
| SON-02 | [身份与专属声音档案](voice-app/issues/02-agent-profiles.md) | 01 |
| SON-03 | [回报收件箱与持久去重](voice-app/issues/03-durable-inbox.md) | 02 |
| SON-04 | [Codex、Antigravity 与 Bot 回报接入](voice-app/issues/04-source-adapters.md) | 03 |
| SON-05 | [Yobiru 可选接入与配对](voice-app/issues/05-yobiru.md) | 03 |
| SON-06 | [三栏窗口、声音面板与收件箱交互](voice-app/issues/06-desktop-interface.md) | 02,03 |
| SON-07 | [播放器、全文分段与故障恢复](voice-app/issues/07-playback-fulltext.md) | 01,02,03 |
| SON-08 | [可选摘要与语言处理](voice-app/issues/08-summary-language.md) | 02,03 |
| SON-09 | [免开发环境引导与独立分发](voice-app/issues/09-onboarding-distribution.md) | 04,06,07 |
| SON-10 | [多来源、多音色发布验收](voice-app/issues/10-release-acceptance.md) | 04,05,06,07,08,09 |

SON-04 的后续实现由 M5 承接，SON-06/07 由 M1–M3 承接，SON-08 由 M6 承接；SON-05 的真实跨机剩余验收并入 #9。SON-09 的实现交付不代表签名、公证及全部陌生用户验收完成。

早期证据保留：[本机闭环](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/native-app-loop.md)、[来源续接](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/source-app-continuation.md)。这些是对应版本的记录，不替代后续多来源验收。
