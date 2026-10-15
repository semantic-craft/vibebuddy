# 菜单栏待播放计数与历史全部已读

日期：2026-10-15。来源：用户截图中的 2,000 条未读及本轮明确要求。基线 `6f3c3ed`；分支 `codex/menu-queue-read-20261015`，独立 clone，原工作区不切分支、不覆盖其 AGENTS.md 改动。

## 最终行为

- 菜单栏、状态点和辅助功能文案按待播放队列，复用 `PlaybackController.pendingCount`，排除当前项；零条隐藏数字，暂停保留等待项。
- 历史显示全部未读数；「全部标为已读」覆盖所有已保存回报，不受最近 50 条、平台、搜索或筛选限制，一次持久保存。空收件箱或全已读时禁用按钮，底层也不额外写盘。
- 正文、数量、播放结果、队列及暂停状态保留；新回报仍未读，原有单条标回未读操作保留。

## 回退测试

先只提取原菜单计数为实际 View 使用的属性，未改变行为。运行 `swift test --filter MenuBarShellTests/testMenuCountTracksPlaybackQueueInsteadOfUnreadHistory`：2,000 条合成未读回报、10 条排队，旧实现有四个精确失败，修复后通过：

```text
2000 != 0   # 只有历史，没有队列
2000 != 10  # 十条排队
1999 != 10  # 已读不应改变排队数
1999 != 0   # 清空队列后数字归零
```

另外新增活跃项排除、暂停和批量已读不改变等待数的测试；用跨说话者 75 条回报比较完整快照及重新打开的存储，仅已读标记改变，重复操作无变化、新回报仍未读；空收件箱不创建文件。

## 本轮检查

| 检查 | 结果 |
| --- | --- |
| `swift build` | 通过 |
| `swift test` | XCTest Core 148（3 跳过）、App 131（5 跳过）；Swift Testing 58 项。共 337 项，329 通过、8 跳过、0 失败 |
| `bash scripts/check-design.sh`、`git diff --check` | 通过 |
| `bash scripts/build-app.sh` | release 编译、ad-hoc 签名与验签通过；未注册构建路径的 `lsregister -u` 返回 -10814，收尾仅告警 |
| 原生隔离 smoke | PID 54905，UUID `C250DC8D-0046-41D9-98C3-87C7CECB759D`；47 passed / 0 failed / 1 skipped，见 [结果](menu-queue-read-20261015-smoke.json) |

8 项测试跳过均为既有 opt-in 真实来源、真实用户数据或服务路径。本轮使用 fixture 和内存凭据。原生 smoke 跳过搜索快捷键焦点检查：宿主未授予前台或 keyWindow，未计作通过。

## 原生界面操作

从受验 release 产物复制 QA 包，仅修改 QA bundle ID 为 `com.sonori.agentvoice.verify.menu-queue-read` 后重新 ad-hoc 签名，用 `--ui-smoke-test --lineup-preview` 启动。CUA 连接此明确 ID，不操作日常 App。

1. 历史显示「未读 14 条」；在「未读」筛选下点击全部已读。
2. 原生 AX 观察到「未读 0 条」、按钮禁用、未读列表为空。
3. 切回「全部」，14 条保留，行状态为「已读、未播」。
4. 用「查看最近回报」选中示例，点击「朗读回报」。队列为「已暂停 · 1」，回报为「已读、排队」。未播放音频或调用线上服务。
5. 只读核对该 UUID 的隔离 manifest：14 条、未读 0、队列 1、paused true。退出 PID 54905，确认进程结束、隔离目录自动清理。

## 未验证范围

- 未在真实环境验证日常数据，没有替用户执行真实的全部已读；真实 2,000 条问题用合成数据复现。没有安装、合并或替换日常 App。
- 菜单数字 0/10 和活跃项排除通过实际 View 绑定的属性与真实 PlaybackController 测试；未声称菜单数字的完整视觉验收。
- CUA 主窗口截图裁掉 popover 顶部，按钮以原生 AX 和实际点击验收；未完成浅深两套完整截图、完整键盘和 VoiceOver 流程。
- 不改来源接入、历史保留策略、声音、凭据、签名策略或正式安装包。
