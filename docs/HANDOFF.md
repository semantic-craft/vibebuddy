# Sonori 交接

本文件是唯一当前进度入口，控制在 80 行内（规则见 [AGENTS](../AGENTS.md)）。已合并工作的细节在各 PR；2026-10-19 之前的长版交接与全部验收证据在 tag [`docs-archive-20261019`](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/HANDOFF.md)。

## 现状（2026-10-19）

0.5.0（build 8）已发布（[Release](https://github.com/semantic-craft/sonori/releases/tag/v0.5.0)），比 build 6 多了 Claude Code 来源（#175）、按项目分说话者（#176、#177）、固定签名安装（#180）和读屏可操作路径（#168 并入，PR #182）。[#9 发布验收](https://github.com/semantic-craft/sonori/issues/9) 已带已知限制关闭，验收报告在 #9 评论。没有开放的里程碑。

| 层次 | 状态 |
|---|---|
| main | 0.5.0 (8)，tag `v0.5.0` |
| GitHub Release | v0.5.0，附 Apple Development 签名的 zip，[发布说明](releases/v0.5.0.md) |
| 本机安装 | `~/Applications/Sonori.app` 是 0.5.0 (8)，Apple Development 证书签名 |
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

### 用户验收清单（约 5 分钟，可选）

只列自动化和已有证据都覆盖不到、必须由人做的项；格式规则见 [AGENTS](../AGENTS.md)「工作节奏」。安装、钥匙串、真实来源、Claude Code hook、重启保留已由 Codex 真机验收（#9 评论）。

| 项 | 防什么 | 已有证据 | 为什么必须人做 | 时间 |
|---|---|---|---|---|
| 阵容里给两个说话者各试听一次 | 两个声音听不出区别，或语言、语速、音量不对 | 原生自动化播放过两个不同音色；真机试听正常开始、无报错 | 只有人耳能判断是否可区分、是否好听 | 5 分钟 |

## 已知限制（已写进发布说明）

- 内存：一小时常驻相对启动基线增长约 68 MiB，超过旧的 50 MiB 门槛；按 #166 不再阻塞发布，App 内 50 MiB 健康提醒保留。
- MiMo ASR 返回 HTTP 402（不属于播报主功能）；日语摘要有措辞偏差；韩语未经人耳确认。
- VoiceOver（#168）：读屏可操作路径已修——能展开选择音色和各「高级」、历史、状态页折叠组，开关平台接收，从说话者行的操作菜单试听（有回归测试）；未用真实 VoiceOver 朗读完整走查焦点顺序；阵容里按项目归组的文件夹行没有样例可验。
- 整机断网后补收：未测。已有：四个来源 App 离线补收静默入箱、Sonori 单进程断网后不换声且恢复后新回报正常播放；整机 Wi-Fi 断开只多出系统网络切换这一点差别（2026-10-19 用户决定跳过）。
- 未测：注销后登录项自启、系统字号／增强对比度／减弱动态效果、顶部胶囊关闭与切换 Space。都有设置开关或局部证据，没有完整走查。
- 非公证版本，陌生用户首次打开需要在系统设置里放行。

## 下一步

1. 用户试听后若听不出区别或听不到声音，开 issue 作为 0.5.1。
2. 可选：Release 下载包改用 Developer ID 签名并公证（本机已有 Developer ID 证书，公证需要用户的 Apple ID 凭据）。
3. 新功能需求由用户提出后另开里程碑。
4. 实验：Edge 边合成边播保持默认关闭（`defaults write com.sonori.agentvoice experimentalEdgeStreaming -bool YES` 后重启 App 开启）。现在的做法是每段一个播放器，段间会有停顿；要默认开启，得先改成社区通行的连续播放（AVAudioEngine + AVAudioPlayerNode 排队 PCM），见 DECISIONS 2026-10-19。

## 常用入口

```sh
swift build
swift test
bash scripts/build-app.sh
python3 scripts/app-lifecycle.py run --preview lineup
```

安装、升级与卸载见 [INSTALL](INSTALL.md)；验收矩阵见 [SON-10](qa/son10-release-acceptance.md)；产品取舍按工单号搜索 [DECISIONS](DECISIONS.md)；返工教训见 [LESSONS](../LESSONS.md)。
