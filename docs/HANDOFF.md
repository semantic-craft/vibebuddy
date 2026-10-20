# Sonori 交接

本文件是唯一当前进度入口，控制在 80 行内（规则见 [AGENTS](../AGENTS.md)）。已合并工作的细节与验收证据在各 PR。

## 现状（2026-10-20）

main 上在 0.7.0 之后做了「播报优先」精简的前两步和 AgentVibes 里程碑前两步（DECISIONS 2026-10-20）：人设改成 Markdown 文件（内置五个，用户目录可改可加），全局人设在设置页切换、说话者可单独覆盖；两点播报：三平台在智能体接到任务时先说一句开场（人设 `## 开场` 可改口吻，设置页「任务开始时也播报」可关），结束再播完成回报；去掉历史页和 SQLite 收件箱，回报与待播队列只在内存里，说话者与设置写 `state.json`；来源只留 Claude Code、Codex、DeepSeek Harness 三个 Hook 平台，文件轮询、来源发现、ZCode 额度与其余六个平台全部删除，Codex 改走 `~/.codex/hooks.json` 的 Stop 钩子并在 App 内一键安装。未发版、未安装到本机日常 App。

0.7.0（build 11）已发布（[Release](https://github.com/semantic-craft/sonori/releases/tag/v0.7.0)）：选音色改为「语言 → 服务商磁贴 → 音色网格」（#216、#217），按官方音色表补齐韩语等音色（#218、#220），见[发布说明](releases/v0.7.0.md)。

| 层次 | 状态 |
|---|---|
| main | 0.7.0 (11) + 去历史／去 SQLite + 三平台 Hook + 人设文件 + 两点播报（未发版） |
| GitHub Release | v0.7.0，附 Developer ID 签名并公证的 zip，[发布说明](releases/v0.7.0.md) |
| 本机安装 | `~/Applications/Sonori.app` 是 0.7.0 (11)，Apple Development 证书签名 |
| 签名 | 日常安装用 Apple Development 证书（#180）；Release 下载包为 Developer ID 签名并经 Apple 公证（`scripts/notarize-release.sh`） |

## 已有能力

- 菜单栏常驻：播报状态、暂停／继续、跳过、勿扰、待播数量、最近几条回报（重播／复制）；阵容 ⌘L、设置 ⌘,；关窗不退出。
- 来源：Claude Code（`~/.claude/settings.json`，默认关闭，App 内安装）、Codex（`~/.codex/hooks.json`，默认开启，App 内安装）各写 UserPromptSubmit 与 Stop 两条钩子，旧的只有 Stop 的安装在启动时补齐；DeepSeek Harness（`dsh` 插件，默认关闭）在 turn/start 与 turn/end 各转发一次。只接收每轮开始信号和最终回复，不读会话文件。开始播报是 Sonori 自己的一句短语（不经模型），语言跟朗读语言或音色，口吻取人设文件的 `## 开场`；同一会话的结果到了而开场还没播就跳过开场。
- 声音：系统声音、Edge（免密钥）、MiniMax、Gemini、OpenAI、Grok、千问、豆包、MiMo；每个说话者可配专属音色、全文或摘要、朗读语言。人设（`personalities/*.md`）：声线指令、摘要口吻、配套音色与语速音高；全局一个，说话者可单独选。Codex 和 Claude Code 按「平台 × 项目」分说话者，每个项目默认一个不同音色（#176、#177）；DeepSeek Harness 一个平台一个说话者。
- 摘要：千问主服务，Gemini 串行备用，约 100 字。
- 存储与常驻：回报只在内存（每会话最新 2 条、最多 15 个会话，待播与置顶不裁）；`state.json` 只存说话者与设置；没有轮询，状态面板显示运行健康（内存、卡顿、条数）。
- 凭据：语音与摘要共用一个钥匙串层（#214），读写全部离开主线程，超时与拒绝有提示（#156、#161）。

## 开放工单

无。[#9](https://github.com/semantic-craft/sonori/issues/9) 已于 2026-10-19 带已知限制关闭；下面的试听是可选项，听出问题再开 issue。

### 用户验收清单（约 15 分钟，可选）

只列自动化和已有证据都覆盖不到、必须由人做的项；格式规则见 [AGENTS](../AGENTS.md)「工作节奏」。安装、钥匙串、真实来源、Claude Code hook、重启保留已由 Codex 真机验收（#9 评论）。

| 项 | 防什么 | 已有证据 | 为什么必须人做 | 时间 |
|---|---|---|---|---|
| 0.7.0 选音色：阵容侧栏展开「选择音色」，切到韩语，点千问／豆包／MiniMax 磁贴各选一个音色并试听；右键收藏一个后看收藏磁贴 | 新选择器（#217）点不动、选中不保存、试听无反应，或磁贴计数与网格对不上 | 磁贴计数、绑定语言、收藏有单元测试；380pt 宽浅色／深色渲染截图核过布局；电脑操作未获准访问 Sonori QA，没有在运行的 App 里点过 | 代理无法操作 QA 实例，点击和试听只能人做 | 3 分钟 |
| 阵容里给两个说话者各试听一次 | 两个声音听不出区别，或语言、语速、音量不对 | 原生自动化播放过两个不同音色；真机试听正常开始、无报错 | 只有人耳能判断是否可区分、是否好听 | 5 分钟 |
| 升级到 0.6.1 后打开设置 › 服务商与摘要，确认已保存的密钥仍显示已连接，并播一条摘要回报 | 凭据层合并（#214）后读不到已有密钥，或升级后反复弹钥匙串密码框 | 条目服务名、账户名、标签、访问级别逐字未变；凭据测试与隔离实例 46/46 全绿 | 代理不能读写真实钥匙串，只有用户本机能确认 | 2 分钟 |
| 播报控制回归（`PlaybackSession` 重构后）：真实回报播放中暂停／继续、跳过；Edge 或云端限流倒计时中暂停再继续；断网让 Edge 失败后换系统声音 | 重构后暂停接不上原处、跳过后上一条又响、退避中暂停仍自行重试、换声后无声或重复播报 | 不改行为的重构；云端、朗读、提示音、引导四组播放测试全绿，覆盖跳过、退避中暂停、换系统声音的状态变化（stub 合成器与播放器） | 测试只验状态与回调，不出真声；是否真的停住、接续、无重叠只能用耳朵听 | 5 分钟 |

## 已知限制（已写进发布说明）

- 去历史后：重启不保留回报与待播队列；回报的「已读」状态和历史页一并移除。
- 三平台 Hook 后：Codex 用 `~/.codex/hooks.json` 的原生 Stop／UserPromptSubmit 钩子（Codex 协议里 `HookEventName` 两者都有；UserPromptSubmit 载荷按运行时构造推断为 `session_id`、`turn_id`、`prompt`、`cwd`，hooks crate 未在参考索引里，字段名未在真机核实），没有改用 `config.toml` 的 `notify`；是否需要在 `config.toml` 打开 `features.codex_hooks` 未在真机核实，安装后第一轮没收到回报时先查这一项。重启后 Hook 重投的同一轮会再播一次（进程内去重）。Claude Code 的开始事件没有 turn_id，按会话内提示词去重：同一会话连续两次一字不差的提示只播一次开场。旧版导入的 Cursor／Antigravity／Grok／OpenCode／ZCode 说话者在加载时删除。

- 内存：一小时常驻相对启动基线增长约 68 MiB，超过旧的 50 MiB 门槛；按 #166 不再阻塞发布，App 内 50 MiB 健康提醒保留。
- MiMo ASR 返回 HTTP 402（不属于播报主功能）；日语摘要有措辞偏差；韩语未经人耳确认。
- VoiceOver（#168）：读屏可操作路径已修——能展开选择音色和各「高级」、历史、状态页折叠组，开关平台接收，从说话者行的操作菜单试听（有回归测试）；未用真实 VoiceOver 朗读完整走查焦点顺序；阵容里按项目归组的文件夹行没有样例可验。
- 整机断网后补收：未测。已有：四个来源 App 离线补收静默入箱、Sonori 单进程断网后不换声且恢复后新回报正常播放；整机 Wi-Fi 断开只多出系统网络切换这一点差别（2026-10-19 用户决定跳过）。
- 未测：注销后登录项自启、系统字号／增强对比度／减弱动态效果、顶部胶囊关闭与切换 Space。都有设置开关或局部证据，没有完整走查。
- 下载包已公证，但没有在全新 macOS 用户账号上做安装验收。

## 下一步

0. AgentVibes 里程碑：① 人设文件、② 两点播报已合并；③ 前缀语、会话自我介绍、项目级静音另开 PR。三平台两点播报只在隔离实例（fixture 合成器）验过，未在真实 Claude Code／Codex／dsh 会话里听过开场。
1. 用户试听后若听不出区别或听不到声音，开 issue 作为 0.5.1。
2. 新功能需求由用户提出后另开里程碑。
3. 架构评审已全部落地；剩下的是上面两项人工回归。摘要条目暂不加语音那样的 ACL 修复，出现实际授权问题再做（DECISIONS 2026-10-19）。
4. 实验：Edge 边合成边播保持默认关闭（`defaults write com.sonori.agentvoice experimentalEdgeStreaming -bool YES` 后重启 App 开启）。现在的做法是每段一个播放器，段间会有停顿；要默认开启，得先改成社区通行的连续播放（AVAudioEngine + AVAudioPlayerNode 排队 PCM），见 DECISIONS 2026-10-19。

## 常用入口

```sh
swift build
swift test
bash scripts/build-app.sh
python3 scripts/app-lifecycle.py run --preview lineup
```

安装、升级与卸载见 [INSTALL](INSTALL.md)；产品取舍按工单号搜索 [DECISIONS](DECISIONS.md)；返工教训见 [LESSONS](../LESSONS.md)。
