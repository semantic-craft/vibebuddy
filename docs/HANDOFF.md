# Sonori 交接

本文件是唯一当前进度入口，控制在 80 行内（规则见 [AGENTS](../AGENTS.md)）。已合并工作的细节与验收证据在各 PR。

## 现状（2026-10-21）

0.9.0（build 24）已正式发布，包含 Grok Build 原生 Hook 恢复、Antigravity 接入、平台音色统一、人设／音色／演绎／播报内容解耦与神社铃图标（[发布说明](releases/v0.9.0.md)）。Grok Build 的真实中文开场与完成已获用户听感确认，正式签名、公证与发布状态见下表。0.8.0（build 18）是上一公开版本。

| 层次 | 状态 |
|---|---|
| main | 0.9.0 (24)，已发版；构建／公证／原生隔离检查通过 |
| GitHub Release | [v0.9.0](https://github.com/semantic-craft/sonori/releases/tag/v0.9.0)，arm64 ZIP 与 SHA256 已上传并回下载核对；Developer ID／公证／Gatekeeper 通过，[发布说明](releases/v0.9.0.md) |
| 本机安装 | `~/Applications/Sonori.app` 已更新为 0.9.0 (26)，固定 Apple Development 签名；含 #290 DSH 无插件只读监听。真实 Desktop 任务已触发 Japanese_ColdQueen 正文播放，build 25 与整合主线后的 build 26 均获用户确认正文一次；历史跳过、重复通知回归通过；真实重启后队列为 0、等待新任务，未补播 |
| 签名 | 日常安装用 Apple Development 证书（#180）；Release 下载包为 Developer ID 签名并经 Apple 公证（`scripts/notarize-release.sh`） |

## 已有能力

- Grok Build 已恢复原生 Hook 接入：设置 › 平台安装到 `~/.grok/hooks/sonori.json`，新会话生效；按项目配声音，接开场与完成，兼容 Claude Hook 转发并去重，不读会话文件。上游 `Stop` 可被其他 Hook 要求继续，变更的回复会再报；Grok CLI 1.0.62 真实简单任务在日常 build 23 完成；Grok 平台设为中文、保留 Gemini Aoede，开场与完成均实际播放，用户确认“两段中文都听到了”（[验收记录](https://github.com/semantic-craft/sonori/pull/276#issuecomment-6294759732)）。

- Grok Bot 重新接入（未发版）：Grok Bot 没有本机 Hook，开启后 Sonori 用 FSEvents 只监视 `~/Library/Application Support/Grok Bot/sand-client-persistence`，只读名册与私聊转录文件，开启之后的新消息才播；每个 Bot 一个说话者（`bot:<id>`，名为「Grok Bot · 〈Bot 名〉」），各配各的声音；用户发消息时开场、Bot 回复时朗读，群聊与 Bot 间转发不播；回报只在内存，不读登录信息。只在 fixture 上验过，未在真实 Grok Bot 上听过。
- Herdr（#283，未发版）：开启后连 Herdr 本机 socket，只订阅智能体状态，不读窗格内容、不往 Herdr 写东西；开始播开场、完成说「完成了」、等授权说「在等你确认」（固定短句，不调摘要）；按「智能体 × 项目」分说话者；Claude Code、Codex、Antigravity、Grok Build、DeepSeek Harness 由各自 Hook 播，Herdr 里跳过。只在模拟 socket 上验过。
- 菜单栏常驻：正在播的一条置顶（说话者、人设 · 音色、文本），暂停／跳过／静音 15 分钟（全局勿扰加倒计时），全局人设一键切换，最近 3 条可重播（右键复制原文）；阵容 ⌘L、设置 ⌘,；关窗不退出。阵容按「平台 › 项目」分组，每个项目说话者行有静音开关；侧栏抽屉可选人设、填前缀语、开关自我介绍。设置 › 人设是双列卡片（试听、用作全局、编辑文件、新建人设）。
- 来源：Claude Code（`~/.claude/settings.json`，默认关闭，App 内安装）、Codex（`~/.codex/hooks.json`，默认开启，App 内安装）各写 UserPromptSubmit 与 Stop 两条钩子，旧的只有 Stop 的安装在启动时补齐；DeepSeek Harness（默认关闭）无需插件，只读监听 V4 会话文件新增的 turn/start 与完成 turn/end；不复制正文、不补播启用前任务；Antigravity（`~/.gemini/config/hooks.json` 的 `sonori` 组，默认关闭，App 内安装，桌面 App／IDE／agy 共用）PreInvocation 做开场、Stop 做回报，钩子不带正文，Sonori 按钩子给的 `transcriptPath` 读一次该轮尾部（只认 `~/.gemini/antigravity*/brain/<会话>/…/transcript.jsonl`，有 `transcript_full.jsonl` 优先）。Grok Build（默认关闭）用原生 `UserPromptSubmit`／`Stop`；Claude Code、Codex、Grok Build 只接收每轮开始信号和最终回复，不读会话文件。开始播报是 Sonori 自己的一句短语（不经模型），语言跟朗读语言或音色，口吻取人设文件的 `## 开场`；同一会话的结果到了而开场还没播就跳过开场。
- 声音：系统声音、Edge（免密钥）、MiniMax、Gemini、OpenAI、Grok、千问、豆包、MiMo；每个说话者可配专属音色、全文或摘要、朗读语言。人设（`personalities/*.md`）：声线指令、摘要口吻、配套音色与语速音高；全局一个，说话者可单独选。Codex、Claude Code、Grok Build 按「平台 × 项目」分说话者，项目默认跟随平台、可单独选择；平台设置与阵容入口共用一份音色（#274）；DeepSeek Harness 一个平台一个说话者。
- 播报规则（设置 › 播报）：任务开始／完成两个时机开关；前缀语三种模式（只念说话者名、平台 + 项目名、自定义），说话者可填自己的前缀；新会话第一次开口先「我是〈说话者〉，使用〈人设〉人设」（进程内记一次）；项目级静音：回报照收、标跳过、不入队，页面列出静音项目可恢复。
- 摘要：千问主服务，Gemini 串行备用，约 100 字。
- 存储与常驻：回报只在内存（每会话最新 2 条、最多 15 个会话，待播与置顶不裁）；`state.json` 只存说话者与设置；DSH／Grok Bot 用文件变化通知读取新增内容，Herdr 订阅状态，其余来源用 Hook；状态面板显示运行健康（内存、卡顿、条数）。
- 凭据：语音与摘要共用一个钥匙串层（#214），读写全部离开主线程，超时与拒绝有提示（#156、#161）。

## 开放工单

人设／播报内容／音色／演绎解耦（用户 2026-10-20 批准）四张工单全部完成：#261 固定音色、独立演绎（#265）；#262 播报形态各有上限（#266）；#263 演绎转供应商指令、对比试听（#267）；#264 预设拆解界面（#270）。#264 之后阵容侧栏说话者面板分三块：快捷预设卡（人设卡 + 只改播报内容的「行动优先」）点卡先展开「会改哪几项／保持哪几项」再应用，只写列出的字段，人设 `voices:` 作推荐音色；「当前组合」四行各带来源角标（来自〈预设〉／已单独改／自定），标题随状态变；「这条回报会这样播」用一条固定示例按人设×形态显示手写示意文本、字数与上限、指令原文和「speaker 保持 X」。播报内容仍是全局偏好，侧栏改它会改所有读摘要的说话者（确认块和行下都写明）。

#259 已修复人设生效反馈、项目级声音范围和 Antigravity 首次引导；回归、构建与隔离 Computer Use 证据见关联 PR。本机日常 App 现为 0.9.0 build 26（含 #290 DSH 只读监听）。[#9](https://github.com/semantic-craft/sonori/issues/9) 已于 2026-10-19 带已知限制关闭；下面的试听是可选项，听出问题再开 issue。

### 用户验收清单（约 13 分钟，真机试听）

只列自动化和已有证据都覆盖不到、必须由人做的项；格式规则见 [AGENTS](../AGENTS.md)「工作节奏」。前提：本机已是 0.9.0 build 26（上表）；#240 后重启不再保留暂停，#245 后阵容行写明音色来源（跟随平台默认／跟随某说话者／自动错开）。Codex 第一轮没收到回报，先查 `~/.codex/config.toml` 是否需要打开 `features.codex_hooks`（见已知限制），再重跑一轮。

| 项 | 防什么 | 已有证据 | 为什么必须人做 | 时间 |
|---|---|---|---|---|
| 设置 › 平台里给 Claude Code 和 Codex 各点「安装 Hook」（已装过旧版显示「更新 Hook」），然后各跑一轮真实任务，每轮应听到开场一句和完成回报各一次 | 安装器写坏真实 `settings.json`／`hooks.json`，真实载荷字段与 fixture 不符导致收不到或重复播，开场与完成播成两次或一次没有 | 三平台 UserPromptSubmit + Stop 在隔离实例（fixture 合成器）各播一次；安装器只在仓库 fixture 的临时 home 验过；Codex UserPromptSubmit 字段名未在真机核实 | 代理不得读写真实 `~/.claude`、`~/.codex`，也不能替用户点 Hook 安装；真实 CLI 发出的载荷只有真机能产生 | 4 分钟 |
| 设置 › 平台 › Antigravity 点「安装 Hook」，在 Antigravity 桌面版（IDE 或 App）新开会话跑一轮任务，应听到开场一句和完成回报各一次；再跑第二轮，开场应再播一次 | 真实 `transcript.jsonl` 记录格式与 fixture 不符（收不到正文或念出中间叙述）、PreInvocation 时本轮用户输入尚未写入 transcript（没有开场）、`fullyIdle` 两次 Stop 播成两次、Antigravity 不认 `sonori` 组的写法 | 解码器、安装器、转发脚本有回归测试；transcript 格式按两个第三方解析器的共同约定；官方文档未给记录格式和 PreInvocation 时序 | 代理不得读真实 `~/.gemini`，真实钩子载荷与 transcript 只有真机能产生 | 3 分钟 |
| 菜单栏面板或设置 › 人设换一个全局人设，再跑一轮任务 | 切换不生效（还是旧声线／旧口吻），或开场短语没跟人设 `## 开场` 变 | 人设文件解析、全局切换与说话者覆盖有单元测试；设置页截图核过 | 声线和口吻变没变只有耳朵能判断 | 2 分钟 |
| 阵容 ⌘L 里给当前项目的说话者打开静音开关，再跑一轮任务；确认整轮不出声，设置 › 播报「静音的项目」里能看到它；关掉静音后再跑一轮恢复 | 静音了还响，或恢复后不响；静音被当成全局勿扰影响别的项目 | 项目级静音在隔离实例验过：回报照收、标跳过、不入队；静音开关有回归测试 | 真实回报是否真的无声、恢复是否及时只能真机听 | 2 分钟 |
| 听上面几轮的开头：前缀语（默认只念说话者名，可在设置 › 播报换成「平台 + 项目名」）和新会话第一次的「我是〈说话者〉，使用〈人设〉人设」是否清楚、不啰嗦、不重复 | 前缀和自我介绍念成一串听不清，每轮都重复自我介绍，或自定义前缀没生效 | 隔离实例的 `spokenList` 核过每条播报的 prefix／introduction 文本；自我介绍进程内只记一次有测试 | 听感（语速、停顿、是否啰嗦）只能人判断 | 2 分钟 |

听出问题开 issue（注明当前版本），附平台、人设、听到的内容和期望。

## 已知限制（已写进发布说明）

- 去历史后：重启不保留回报与待播队列；回报的「已读」状态和历史页一并移除。
- 三平台 Hook 后：Codex 用 `~/.codex/hooks.json` 的原生 Stop／UserPromptSubmit 钩子（Codex 协议里 `HookEventName` 两者都有；UserPromptSubmit 载荷按运行时构造推断为 `session_id`、`turn_id`、`prompt`、`cwd`，hooks crate 未在参考索引里，字段名未在真机核实），没有改用 `config.toml` 的 `notify`；是否需要在 `config.toml` 打开 `features.codex_hooks` 未在真机核实，安装后第一轮没收到回报时先查这一项。重启后 Hook 重投的同一轮会再播一次（进程内去重）。Claude Code 的开始事件没有 turn_id，按会话内提示词去重：同一会话连续两次一字不差的提示只播一次开场。旧版导入的 Cursor／Grok Bot／OpenCode／ZCode 说话者在加载时删除（Antigravity 自 #256、Grok Build 恢复接入后不再删）。
- Antigravity（#256）：官方只文档化了钩子字段，transcript 记录格式（`USER_INPUT/USER_EXPLICIT`、`PLANNER_RESPONSE`）按第三方解析器约定实现，格式变了会静默收不到；PreInvocation 每次调模型都触发，靠「同一提示词只播一次开场」去重，`invocationNum` 按轮还是按会话计数未核实；Stop 以 `error` 非空判失败、末尾连续 `PLANNER_RESPONSE` 为回报，中途等待授权是否触发 Stop 未核实；每个钩子读一次 transcript 尾部（最多 1 MiB），长会话一轮多次调模型会多读几次。
- Grok Bot：读的是客户端缓存（Grok Bot 0.72.1 的格式，非公开接口），格式变了会静默收不到；Bot 回复先写入客户端缓存才会播，App 未打开时不播；旧版 `grok-bot-cache` 说话者的声音设置不迁移。
- Herdr：状态来自 Herdr 自己的判断（多数智能体靠读屏），误判会跟着误播；Antigravity／Grok 回到提示符即算完成；只连默认 socket，不支持命名会话与远程机器。
- 内存：一小时常驻相对启动基线增长约 68 MiB，超过旧的 50 MiB 门槛；按 #166 不再阻塞发布，App 内 50 MiB 健康提醒保留。
- MiMo ASR 返回 HTTP 402（不属于播报主功能）；日语摘要有措辞偏差；韩语未经人耳确认。
- VoiceOver（#168）：读屏可操作路径已修——能展开选择音色和各「高级」、历史、状态页折叠组，开关平台接收，从说话者行的操作菜单试听（有回归测试）；未用真实 VoiceOver 朗读完整走查焦点顺序；阵容里按项目归组的文件夹行没有样例可验。
- 整机断网后补收：未测。已有：四个来源 App 离线补收静默入箱、Sonori 单进程断网后不换声且恢复后新回报正常播放；整机 Wi-Fi 断开只多出系统网络切换这一点差别（2026-10-19 用户决定跳过）。
- 阵容窗口打开时键盘焦点在工具栏搜索框（AppKit 默认第一响应者），不在列表；接入卡链接已不抢焦点（#239）。
- 未测：注销后登录项自启、系统字号／增强对比度／减弱动态效果、顶部胶囊关闭与切换 Space。都有设置开关或局部证据，没有完整走查。
- 下载包已公证，但没有在全新 macOS 用户账号上做安装验收。

## 下一步

0. Antigravity 接入（#256）已合并并装成本机 build 19，按验收清单第二项真机试听；听不到或念错再开 issue。AgentVibes 里程碑 ①②③ 全部合并并装成本机 build 12。三平台两点播报与前缀语只在隔离实例（fixture 合成器）验过，Claude Code／Codex 的完整两点播报仍待核实，DSH 正文已获真实听感确认，按上面的试听清单做；四个界面只截图核对，未用鼠标走完每个控件。
1. 解耦里程碑四张工单已全部合并，没有开放工单。未在真实服务上验过的：#261／#263 人耳听感（同一音色换演绎是否可辨、豆包指令对少女音色的实际效果）、#262 四种形态的真实模型输出、推荐音色在已连接的 MiniMax／豆包／千问上的实际应用（隔离 QA 没有云端凭据，只在单元测试里验过）。本机已装 0.9.0 build 26，平台设置与阵容两入口的真实界面一致性已验证；下一步在真实会话里听一轮，听出问题再开 issue。
2. #259：系统人设应用语速与音高、摘要口吻独立于声音服务；首次引导可先存平台声音再验证最终回报。日常安装与真实云端听感仍按各自证据验收。
3. 架构评审已全部落地；剩下的是上面两项人工回归。摘要条目暂不加语音那样的 ACL 修复，出现实际授权问题再做（DECISIONS 2026-10-19）。
4. 实验：Edge 边合成边播保持默认关闭（`defaults write com.sonori.agentvoice experimentalEdgeStreaming -bool YES` 后重启 App 开启）。现在的做法是每段一个播放器，段间会有停顿；要默认开启，得先改成社区通行的连续播放（AVAudioEngine + AVAudioPlayerNode 排队 PCM），见 DECISIONS 2026-10-19。

## 常用入口
```sh
swift build
swift test
bash scripts/build-app.sh
python3 scripts/app-lifecycle.py run --preview lineup --open menu-panel   # --open 把菜单栏面板也开成窗口，供截图
```
安装、升级与卸载见 [INSTALL](INSTALL.md)；产品取舍按工单号搜索 [DECISIONS](DECISIONS.md)；返工教训见 [LESSONS](../LESSONS.md)。
