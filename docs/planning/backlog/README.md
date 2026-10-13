# Sonori tickets

[产品 Spec](voice-app/PRD.md)。依赖完成后开工；Execution 独立记录实施状态，完成票据保留验收链接。

| ID | 内容 | 依赖 | 执行状态 | 当前状态（2026-10-12） |
|---|---|---|---|---|
| SON-01 | [独立项目与声音模块移植](voice-app/issues/01-project-audio-port.md) | 无 | completed | done (PR #1) |
| SON-02 | [身份与专属声音档案](voice-app/issues/02-agent-profiles.md) | 01 | completed | done (PR #1) |
| SON-03 | [回报收件箱与持久去重](voice-app/issues/03-durable-inbox.md) | 02 | completed | done (PR #1) |
| SON-04 | [Codex、Antigravity 与 Bot 回报接入](voice-app/issues/04-source-adapters.md) | 03 | in-progress | superseded by SPEC-ui-v1 M5 → [#6](https://github.com/semantic-craft/sonori/issues/6) |
| SON-05 | [Yobiru 可选接入与配对](voice-app/issues/05-yobiru.md) | 03 | not-started | open → [#9](https://github.com/semantic-craft/sonori/issues/9)（并入发布验收） |
| SON-06 | [三栏窗口、声音面板与收件箱交互](voice-app/issues/06-desktop-interface.md) | 02,03 | in-progress | superseded by SPEC-ui-v1 M1–M2 (PR #2, #3) |
| SON-07 | [播放器、全文分段与故障恢复](voice-app/issues/07-playback-fulltext.md) | 01,02,03 | in-progress | superseded by SPEC-ui-v1 M3 (PR #4) |
| SON-08 | [可选摘要与语言处理](voice-app/issues/08-summary-language.md) | 02,03 | not-started | superseded by SPEC-ui-v1 M6 → [#7](https://github.com/semantic-craft/sonori/issues/7) |
| SON-09 | [免开发环境引导与独立分发](voice-app/issues/09-onboarding-distribution.md) | 04,06,07 | in-progress | open → [#8](https://github.com/semantic-craft/sonori/issues/8) |
| SON-10 | [多来源、多音色发布验收](voice-app/issues/10-release-acceptance.md) | 04,05,06,07,08,09 | not-started | open → [#9](https://github.com/semantic-craft/sonori/issues/9) |

2026-10-12 起，新工作以 [SPEC-ui-v1](voice-app/SPEC-ui-v1.md) 和 GitHub issue 为准：M4 #5、M5 #6、M6 #7、SON-09 #8、SON-10 #9。上表“执行状态”列保留历史记录。

当前交付为 Codex + 系统语音的本机闭环，未等同多来源发行完成。详见 [验证记录](../../qa/native-app-loop.md)。

续接进展：Codex 真实新回报播放与重启已验；Antigravity CLI/Bot 缓存已接入并验证真实历史入箱，SON-04 仍待实时新事件与桌面覆盖。见[续接验收](../../qa/source-app-continuation.md)。

## 2026-10-14 工作状态面板 v1

新增已确认的[工作状态规格与 WS-01–WS-07 工单](work-status/README.md)。本主题以本地文档为当前入口；仅完成规划，所有工单 `Execution: awaiting-explicit-execute`，不改变旧 SON 工单状态或既有功能的实施授权。
