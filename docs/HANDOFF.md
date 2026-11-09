# Sonori 当前交接

当前能力见 [README](../README.md)，实现约束见 [DECISIONS](DECISIONS.md)，安装见 [INSTALL](INSTALL.md)。已完成工作的细节留在 PR 与 GitHub Release。

## 版本与交付（2026-11-09）

- 架构迁移：全仓已完成 MSIME 式分层架构迁移，由 6-crate 纯 Rust 业务内核（`sonori-contract`、`sonori-domain`、`sonori-ingest`、`sonori-audio`、`sonori-host-api`、`sonori-app`）经版本化 C ABI（`include/sonori_host_api.h`）驱动 `platforms/macos` 原生 AppKit/SwiftUI 宿主（`NSStatusItem` 五态铃铛、`MenuBarPanel`、`CapsulePanel`、阵容墙、四段折叠声音抽屉、六栏设置窗与三步引导），彻底清空 GPUI 依赖；59 项 Rust 测试、11 项原生 Swift 宿主测试、8 份黄金测试集与隔离真窗预览验收全绿。
- 公开版：[0.14.0 build 33](https://github.com/semantic-craft/sonori/releases/tag/v0.14.0) 已发布 arm64 安装包与 Cindy 插件包，Developer ID 签名、Apple 公证、staple 和 Gatekeeper 通过；包含 ZCode 原生 Hook 播报（#368）、服务商音色直达与 11 条 UI 原则整改（#371）、Cindy 官方图标与回报播报（#362、#364、#366）及日语短讯修复。
- 本机：`~/Applications/Sonori.app` 已更新为原生 AppKit/SwiftUI 宿主 + Rust 内核新版 0.14.0 build 33（PID 90836），沿用 Apple Development 固定签名，安装器按登录环境启动并核对环境变量名；保留原设置，Cindy 插件保持启用。日常包不套用公开包的公证结论。
- 真实听感证据：DSH 桌面任务正文只播一次（0.10.1，[PR #291](https://github.com/semantic-craft/sonori/pull/291)、[PR #296](https://github.com/semantic-craft/sonori/pull/296)）与 Grok Build 中文开场／完成（build 23，[验收](https://github.com/semantic-craft/sonori/pull/276#issuecomment-6294759732)）已由用户确认；都是当时的证据，不代表新发行包重跑。
- 回报、队列和去重水位只在内存；`state.json` 保存说话者与设置。DSH／Grok Bot 监听文件新增，Herdr 订阅状态，其余来源走 Hook。ZCode 已按原生 Hook 接回（#368，上游 v3.17.2）：11-06 经用户授权，代理在本机设置 › 平台装好 Hook；桌面 App 会话与 CLI 回合的开场、完成都送到了日常 App。
- 本机声音（11-07）：设置 › 声音与摘要里 OpenAI 重新测试通过（显示「已连接」）；Antigravity 与 ZCode 平台默认均已设为 OpenAI marin、读摘要·日文（Antigravity 下 7 个说话者跟随 marin）；系统日志 `Playback` 已确认 `played antigravity openai`（`f8476b6c`、`5ad888e2`、`db9acd5a`、`726a673a`）与 `played zcode openai`（`7250d987`、`2aa2ada0`、`0edf3b94`、`fd434dfa`）真实播完。ZCode 与 Grok Bot 平台保持开启「允许备用声音」。
- 日语简短摘要为两三句新闻短讯，目标 80–120 字、上限 160 字；本轮将 Codex 从读原文切到简短摘要，项目回读为读摘要／日文，Gentle Butler 音色不变；已送入长版本说明试听，人耳确认仍按下表。

### 用户验收清单（约 16 分钟，真机试听）

只列自动化和已有证据都覆盖不到、必须由人做的项；格式规则见 [AGENTS](../AGENTS.md)「工作节奏」。前提：使用上文列出的本机安装版本；重启不保留暂停，项目声音默认跟随平台，可单独覆盖。Codex 第一轮没收到回报，先查 `~/.codex/config.toml` 是否需要打开 `features.codex_hooks`（见已知限制），再重跑一轮。

| 项 | 防什么 | 已有证据 | 为什么必须人做 | 时间 |
|---|---|---|---|---|
| 设置 › 平台里给 Claude Code 和 Codex 各点行内「安装 Hook」（已装过的在详情页显示「更新 Hook」或「重新安装」），然后各跑一轮真实任务，每轮应听到开场一句和完成回报各一次 | 安装器写坏真实 `settings.json`／`hooks.json`，真实载荷字段与 fixture 不符导致收不到或重复播，开场与完成播成两次或一次没有 | 两平台 UserPromptSubmit + Stop 在隔离实例（fixture 合成器）各播一次；安装器只在仓库 fixture 的临时 home 验过；Codex UserPromptSubmit 字段名未在真机核实 | 代理不得读写真实 `~/.claude`、`~/.codex`，也不能替用户点 Hook 安装；真实使用中的听感与所选音色只有真机能确认 | 4 分钟 |
| 在 Antigravity 桌面 App（2.6.0 及以上；IDE 共用同一组钩子）新开会话，跑一轮会调用工具的任务，应听到开场一句和完成回报各一次，完成回报只念最后的回复；再跑第二轮，开场应再播一次。Hook 已装在本机；没装过先在设置 › 平台 › Antigravity 点「安装 Hook」 | 真实 transcript 与 fixture 不符（调用工具的回合收不到正文或念出中间叙述）、PreInvocation 时本轮用户输入尚未写入 transcript（没有开场）、`fullyIdle` 两次 Stop 播成两次 | 解码器、安装器、转发脚本有回归测试；transcript 字段与截断回查按 App 2.25 随附的会话记录说明，终止原因按其内置枚举；官方文档未给 PreInvocation 时序。真机 App 2.25.0：按 `sonori` 组调用 PreInvocation／Stop，载荷字段名和 `transcriptPath` 指向完整版已核对（[#341](https://github.com/semantic-craft/sonori/issues/341)）；装上 #343 后在已有会话跑两轮不调用工具的回合，无拒收，前一轮开场与完成各入箱一次，后一轮开场是否入箱分不出，新会话第一轮未测（[#343 评论](https://github.com/semantic-craft/sonori/pull/343#issuecomment-6356415998)） | 代理不得读真实 `~/.gemini`，看不到所念内容；有没有开场、念的是不是最后的回复只有耳朵能判断 | 3 分钟 |
| 菜单栏面板或设置 › 人设换一个全局人设，再跑一轮任务 | 切换不生效（还是旧声线／旧口吻），或开场短语没跟人设 `## 开场` 变 | 人设文件解析、全局切换与说话者覆盖有单元测试；设置页截图核过 | 声线和口吻变没变只有耳朵能判断 | 2 分钟 |
| 阵容 ⌘L 里给当前项目的说话者打开静音开关，再跑一轮任务；确认整轮不出声，设置 › 播报「静音的项目」里能看到它；关掉静音后再跑一轮恢复 | 静音了还响，或恢复后不响；静音被当成全局勿扰影响别的项目 | 项目级静音在隔离实例验过：回报照收、标跳过、不入队；静音开关有回归测试 | 真实回报是否真的无声、恢复是否及时只能真机听 | 2 分钟 |
| 设置 › 声音与摘要选 Gemini 3.8 Flash、简短形态，阵容里把说话者的「内容」设为「读摘要」；跑一轮回复很长的真实任务（如做完一次改动或解释一段代码），再跑一轮回复只有一两句的任务。当前版本中，日语长回复应压成两三句新闻短讯，先结果、再重要限制或判断事项，不念路径和哈希；短回复可一句结束 | 日语仍冗长，或压缩时漏掉重要限制、明确待办；不合规后拒播 | 本轮离线回归覆盖 160 字、三句上限、一次重写及再次不合规拒绝；#353 的真实播放是旧构建证据，本轮未跑真实模型与试听 | 压缩后好不好懂、重要限制有没有讲清仍需真实模型与耳朵判断 | 3 分钟 |
| 听上面几轮的开头：前缀语（默认只念说话者名，可在设置 › 播报换成「平台 + 项目名」）和新会话第一次的「我是〈说话者〉」是否清楚、不啰嗦、不重复 | 前缀和自我介绍念成一串听不清，每轮都重复自我介绍，或自定义前缀没生效 | 隔离实例的 `spokenList` 核过每条播报的 prefix／introduction 文本；自我介绍进程内只记一次有测试 | 听感（语速、停顿、是否啰嗦）只能人判断 | 2 分钟 |

听出问题开 issue（注明当前版本），附平台、人设、听到的内容和期望。

## 已知限制

- 只播启用之后开始的 DSH 新回合；默认 `~/.dsh/sessions`、V4 格式、8192 文件／32 活动回合／16 MiB 帧／256 KiB 正文上限，其他版本不播。里程碑规则仍要求标记，想每轮读正文需选全部朗读。
- 重启清空回报与队列。Hook 去重只在进程内，重投可能再播；Claude Code 同会话完全相同的提示词只播一次开场。Codex 首轮没收到时核对其 `features.codex_hooks`；ZCode 首轮没收到时核对其 `~/.zcode/cli/config.json` 的 `hooks.enabled` 是否为 true（显式关闭时安装器拒绝安装）。安装器和载荷完整性的人工作业见上表。
- Antigravity transcript 按 App 2.25 随附的会话记录说明解析，仍非稳定协议：钩子给完整版或精简版路径，都读精简 transcript 尾部 1 MiB，只对被截断的回复按 `step_index` 回查完整版；取消、出错与达到上限按内置终止原因识别，真实载荷只核对过字段名，没核对取值。格式变化或授权等待的终态仍可能漏收；收不到时查系统日志 `subsystem == "Sonori" AND category == "Hook"` 的原因代码。
- Grok Build 的 Stop 可被其他 Hook 要求继续；最终文本变化时可能再报。ZCode 同理：`stop_hook_active` 的续跑检查点不播，续跑后变化的最终回复按新回执再播；子代理与工作流子会话不播。ZCode 真实验收（11-06／11-07，本机日常 App）：agent-fleet 派发的桌面 App 会话和 CLI 单轮的开场、完成都已送达，11-07 已通过 OpenAI marin 真实合成播完（`played zcode openai`）；带工具回合与人耳听感未确认。Grok Bot 使用 0.72.1 客户端缓存格式，只在缓存写入后播、旧 grok-bot-cache 音色不迁移。Herdr 依赖其状态判断，只连默认本机 socket，不支持命名会话或远程机器。
- 既往一小时常驻相对启动增长约 68 MiB，超过旧 50 MiB 门槛但按 #166 不阻塞发布，健康提醒保留；本轮未跑长期压测。
- MiMo ASR 曾返回 HTTP 402（非播报主功能）；韩语未获人耳确认。#353 在内存核对到 DeepSeek Flash 为日语目标返回中文，识别器正确拒绝，尚未进入 TTS；修复后实际中文返回经一次修正变成日语，MiniMax 与 Gemini 对照均完成摘要正文播放。最终安装包另跑真实摘要验证，听感按用户要求仍标未确认。语言／长度修正最多一次，模型若仍不合规会拒播，不能保证任意输入成功。历史 #346 未留存正文，不能追认当时失败根因。
- 未完整验证 VoiceOver 焦点顺序、注销后登录项自启、系统字号／增强对比度／减弱动态效果、胶囊切换 Space、全新 macOS 账号安装。
- 整机断网未测；既有 App 离线静默入箱、单进程恢复播报已有证据，用户已决定不额外验整机网络切换。
- 阵容初始焦点在工具栏搜索框。Edge 分块流式实验默认关闭，段间停顿尚未解决。

## Cindy 接入

- [Cindy 接入契约与自验证](designs/cindy-announcements.md)：接收端与官方 Forge 0.1.0 插件已随 [v0.13.0](https://github.com/semantic-craft/sonori/releases/tag/v0.13.0) 分发；本机 0.13.0 build 32 已安装，插件保持启用。真实 Codex 引擎短任务已完成：Cindy 最终回复 → Sonori 收到 1 条 → Gemini 播放完成，同一回报标识对应；本次未见其他来源回报。其他引擎、取消／失败、worker 故障及人耳听感未覆盖；不重复已有离线验收。

## 开发入口

回报收不到或没播时查 `/usr/bin/log show --predicate 'subsystem == "Sonori"' --info --last 1h`：类别 `Hook` 记钩子结果，`Playback` 记每条回报的终态与原因代码；因摘要或语言不能播的完成回报会用说话者的音色念一句没播和原因；音色本身合成失败（密钥被拒、限流）时不念，没开「允许备用声音」就整条无声，只在菜单栏面板和设置 › 声音与摘要显示出错。`scripts/check` 做本地离线检查；`bash scripts/build-app.sh` 构建；`python3 scripts/app-lifecycle.py run --preview lineup` 启动隔离实例。日常安装必须带 `SONORI_SIGN_IDENTITY=auto` 构建并走生命周期安装器。临时报告放 `.scratch`，交付后清理。
