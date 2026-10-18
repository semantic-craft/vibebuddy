# SON-07 播放器、全文分段与故障恢复

Status: superseded by SPEC-ui-v1 M3 (PR #4)
Execution: completed via M3 and later playback PRs
Blocked by: 01,02,03

## 范围

接通音频输出、不可变声音配置、队列和播放状态；逐段播放长文本；静音、重播与取消。

## 验收

超过 2000 字符的全文不截断；暂停/跳过可取消生成与播放；多 bot 不重叠；失败可重试且不丢原文。

## 约束

遵循 [Spec](../PRD.md)。只修改 Sonori；真实来源、服务及用户听音尚未验证时不得以构建代替。

## 2026-10-12 实施记录

系统语音串行输出、不可变声音快照、暂停/跳过/当前配置重播、清空待播、停止全部、声音缺失失败和队列恢复已接线。全文按 700 字符分段，11800 字符上限明确拒绝而非截断；超过 2000 字符的完整性由测试验证，原生长全文完整播放仍待验。云端分段输出尚未接入主播放器。

证据：[本机闭环验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/native-app-loop.md)。

真实新 Codex 回报已恢复播放，改用 Reed 重播完成，重启保持已播与未读分离；完整证据见[续接验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/source-app-continuation.md)。本轮未改播放器实现。
