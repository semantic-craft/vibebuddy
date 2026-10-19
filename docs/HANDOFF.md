# Sonori 交接

本文件是唯一当前进度入口，控制在 80 行内（规则见 [AGENTS](../AGENTS.md)）。已合并工作的细节在各 PR；2026-10-19 之前的长版交接与全部验收证据在 tag [`docs-archive-20261019`](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/HANDOFF.md)。

## 现状（2026-10-19）

功能开发已冻结，main 是 0.5.0（build 7）发布候选，比 build 6 多了 Claude Code 来源（#175）、按项目分说话者（#176、#177）和固定签名安装（#180）。剩下的是 [#9 发布验收](https://github.com/semantic-craft/sonori/issues/9) 和正式发版。发版前 main 只收发版阻塞修复。

| 层次 | 状态 |
|---|---|
| main | 0.5.0 (7) 候选 |
| GitHub Release | 最新仍是 v0.3.0；0.5.0 尚未打 tag，[发布说明草稿](releases/v0.5.0.md) |
| 本机安装 | `~/Applications/Sonori.app` 是 0.5.0 (6)，Apple Development 证书签名；验收时从 main 重装为 build 7 |
| 签名 | 日常安装用 Apple Development 证书（#180）；Release 下载包未做 Developer ID 签名与公证 |

## 已有能力

- 菜单栏常驻：播报状态、暂停／继续、跳过、勿扰、待播数量；阵容 ⌘L、设置 ⌘,、历史 ⇧⌘H；关窗不退出。
- 来源：Claude Code（Stop hook，默认关闭，App 内安装）、Codex、Cursor、Antigravity、Grok Bot、Grok Build、Yobiru、OpenCode、ZCode、DeepSeek Harness；按稳定身份管理，离线补收静默入箱。
- 声音：系统声音、Edge（免密钥）、MiniMax、Gemini、OpenAI、Grok、千问、豆包、MiMo；每个说话者可配专属音色、全文或摘要、朗读语言。Codex 和 Claude Code 按「平台 × 项目」分说话者，每个项目默认一个不同音色（#176、#177）；其他平台仍是一个平台一个说话者。
- 摘要：千问主服务，Gemini 串行备用，约 100 字。
- 存储与常驻：SQLite 收件箱，热区 2000 条、冷区 30 天，按活跃度分层轮询，状态面板显示运行健康（#135 全部子项已合并）。
- 凭据：钥匙串读写全部离开主线程，超时有提示（#156、#161）。

## 开放工单

| 工单 | 内容 | 谁来做 |
|---|---|---|
| [#9](https://github.com/semantic-craft/sonori/issues/9) | 发布验收，剩余项见下 | 代理准备，用户确认 |
| [#168](https://github.com/semantic-craft/sonori/issues/168) | 阵容与设置的 VoiceOver 路径。0.5.0 按已知限制发布（2026-10-19 决定）；发版后再做完整读屏走查 | 发版后，代理 |

### 用户验收清单（#9 唯一清单，约 15 分钟）

只列自动化和已有证据都覆盖不到、必须由人做的项；格式规则见 [AGENTS](../AGENTS.md)「工作节奏」。

| 项 | 防什么 | 已有证据 | 为什么必须人做 | 时间 |
|---|---|---|---|---|
| 打开新安装的 App，给两个 bot 各试听一次 | 两个声音听不出区别，或语言、语速、音量不对 | 原生自动化已播放两个不同音色 | 只有人耳能判断是否可区分、是否好听 | 5 分钟 |
| 让 Codex 或 Cursor 完成一个小任务，听 Sonori 播报 | 新安装后首次读真实钥匙串或真实来源出错 | 自动化只用内存凭据和 fixture；#161 的真实钥匙串路径未验 | 真实钥匙串授权框和真实来源只在用户账号里出现 | 3 分钟 |
| 退出再打开，确认设置保留、队列暂停 | 新二进制首次重启丢配置 | 重启保留与暂停有自动化测试，但用内存凭据 | 顺带确认真实钥匙串下的重启；成本低 | 1 分钟 |
| 设置 → 来源 → Claude Code → 「安装 Hook」，新开一个 Claude Code 会话（桌面 App 的 Code 页或命令行）完成一轮，听 Sonori 播报 | 真实 Claude Code 不加载 hook、桌面 App 不读用户 `settings.json`，或安装器碰坏用户已有设置 | 按官方文档格式的 fixture：安装保留其他设置、重试只存一条、子代理不播报；打包 App 用仓库转发脚本收到并去重（隔离端口） | 代理不得改真实 `~/.claude`，真实 Claude Code 事件只能在用户账号里产生 | 3 分钟 |

## 已知限制（发版时写进发布说明）

- 内存：一小时常驻相对启动基线增长约 68 MiB，超过旧的 50 MiB 门槛；按 #166 不再阻塞发布，App 内 50 MiB 健康提醒保留。
- MiMo ASR 返回 HTTP 402（不属于播报主功能）；日语摘要有措辞偏差；韩语未经人耳确认。
- VoiceOver：图标和状态有读屏标签，键盘主路径已验（#164、#165），但没有用 VoiceOver 完整走过阵容和设置。PR #170 遇到的 `WindowSharingSessionButton` 小窗口是 macOS 在窗口被录屏或共享时加的控件，由验收工具的录屏引起；2026-10-19 不录屏时启动隔离实例，Sonori 没有这种窗口。
- 整机断网后补收：未测。已有：四个来源 App 离线补收静默入箱、Sonori 单进程断网后不换声且恢复后新回报正常播放；整机 Wi-Fi 断开只多出系统网络切换这一点差别（2026-10-19 用户决定跳过）。
- 未测：注销后登录项自启、系统字号／增强对比度／减弱动态效果、顶部胶囊关闭与切换 Space。都有设置开关或局部证据，没有完整走查。
- 非公证版本，陌生用户首次打开需要在系统设置里放行。

## 下一步（按顺序）

1. 代理：本 PR 同步发布说明与 build 7，从 main 跑测试、打包和隔离检查。
2. Codex（computer use）：按 PR 评论里的统一验收提示词，从 main 安装 build 7，走用户验收清单里机器能做的部分，回报每项结论；人耳听感部分留给用户在试听时顺带确认。
3. 代理：验收无阻塞问题后打 `v0.5.0` tag、发 GitHub Release（附已知限制），带限制关闭 #9。
4. 发版后：新开会话做 #168 VoiceOver 走查，作为 0.5.1。
5. 可选：Release 下载包改用 Developer ID 签名并公证（本机已有 Developer ID 证书，公证需要用户的 Apple ID 凭据）。

## 常用入口

```sh
swift build
swift test
bash scripts/build-app.sh
python3 scripts/app-lifecycle.py run --preview lineup
```

安装、升级与卸载见 [INSTALL](INSTALL.md)；验收矩阵见 [SON-10](qa/son10-release-acceptance.md)；产品取舍按工单号搜索 [DECISIONS](DECISIONS.md)；返工教训见 [LESSONS](../LESSONS.md)。
