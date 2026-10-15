# ZCode / DeepSeek Harness 接入（2026-10-15）

用户要求接入两家的播报、图标，并明确额度是智谱／Z.ai Coding Plan API Key 的 5 小时与周额度。

## 上游核对与取舍

- [ZCode 官方源码](https://github.com/zai-org/ZCode/tree/aac4755666d09fdcd70272fcf063c077a639015f)：`docs/hooks-runtime-contract.md`、`apps/zcode-cli/packages/core/src/hooks/configured-runner-input.ts` 明确用户配置在 `.zcode/cli/config.json`，事件放在 `hooks.events.Stop`，stdin 保留 `turnId`、`session_id`、`last_assistant_message`。Stop 仅作候选信号，按 session/turn 读取本地 SQLite 最终 anchor 后才入库；不读转录临时文件。
- 同一版本 `docs/coding-plan-quota-remaining-api.md` 及 `packages/services/src/usage-stats/providers/bigmodelUsageQuotaProvider.ts`：GET `/api/monitor/usage/quota/limit`，Authorization 直接传 API Key，不加 Bearer；5h = TOKENS_LIMIT/unit 3/number 5，weekly = TOKENS_LIMIT/unit 6，remaining = 100 − percentage。`nextResetTime` 是毫秒时间戳。
- [ZCode Usage HUD](https://github.com/Void-Man-1/zcode-usage-hud)：已有独立监控实现，但以 Windows、OAuth 登录套餐 billing/balance 为主；不符合本次用户选定的 Coding Plan API Key 范围，未复制其凭据读取/登录代码。
- [DeepSeek 官方源码](https://github.com/deepseek-ai/deepseek-harness/tree/571902028a75c64c1d767f4ae5fd099485f0ddf0)：V4 `session/event`，收集 `assistant/message.message.content` 的 text 块，在 `turn/end.reason.kind == completed` 时发送。子任务用 `header.origin == subagent` 排除；用户 fork 的 parentSession 不是子任务标记。默认持久化可压缩，故不扫描文件。
- [dsh-macos-notify](https://github.com/WShihan/dsh-macos-notify)、[dsh-hooks](https://github.com/PeterBon/dsh-hooks)、[dsh-notify](https://github.com/ikashana/dsh-notify) 提供通知/生命周期接入参考；本轮核对到的 macOS 项目仅 4 commits，不能宣称已成熟。官方仍是 developer preview。按固定源码契约写无第三方依赖的 Sonori 插件；未复制社区实现。

## 使用

两种新来源默认关闭；在 Sonori 设置 → 来源分别启用，并设置各平台音色/朗读规则。每平台一个固定说话者；Hook 完成进入原有摘要和播报队列，重复轮次只保存一次。

ZCode：在仓库根目录运行 `python3 scripts/sonori-hooks.py install --agents zcode`。安装只增加本工具的 Stop hook；保留其他配置及 `hooks.enabled=false`，如原来关闭 hooks 需用户在 ZCode 启用。新会话生效。卸载：`python3 scripts/sonori-hooks.py uninstall --agents zcode`。默认不附带安装新来源。

DeepSeek Harness：在已安装 dsh 的机器、仓库根目录运行 `dsh plugin --profile web add "file:$PWD/scripts/hooks/deepseek-harness"`，然后重启该 profile；TUI 使用相应的 tui profile。插件包提供 `cordis.patch.yml`、纯 JS 与包元数据，不需要编译。Sonori 正常启动会创建自己的 hook-token，插件只读此本机接收令牌，不读模型凭据。远端 harness 不会自动转发到本机。

ZCode 额度（#116 后）：在平台 → ZCode → Coding Plan 额度选择区域，优先选择「ZCode 登录（优先）」并连接客户端额度，复用已有个人 Coding Plan 登录；已启用的连接在 App 重启后自动刷新。登录不可用时可显式切换手动输入，通过安全输入框保存该区 Coding Plan API Key，或使用已保存密钥。两个区域的手动密钥使用 Sonori 自己的独立钥匙串身份；客户端登录不会覆盖手动备用。保存并刷新即启用手动额度连接；额度连接独立于回报接收开关，可用「断开额度」停止并移除两区保存的额度密钥。按 5 分钟轮询，分别显示剩余与重置时间；每窗口低于 10% 提醒一次，恢复到至少 10% 或重置时间进入新窗口后重新武装。勿扰时不出声。不调用重置、购买或充值接口。

网络错误时清空本次读数、显示未知；不展示旧数冒充实时数据。HTTP 限时 15 秒、响应上限 512 KiB，不跟随重定向。未知／非法百分比、重复窗口、过期窗口不提醒。不读取任何真实用户目录作测试。

## 图标与许可

ZCode 白色 Z 使用官方 `packages/ui/src/assets/provider-icons/logo-zai.svg` 的三个前景路径按 24pt 坐标缩放；改动是去掉原背景与渐变，适配 Sonori 的品牌方块。[Apache-2.0 许可全文](../../licenses/ZCode-Apache-2.0.txt)，来源 Z.ai ZCode，上述固定 revision。DeepSeek Harness 复用项目已有 simple-icons CC0 DeepSeek 矢量路径，保持蓝色品牌底。没有更换 Sonori 自己的 App 图标。

## 验收

见本目录后续记录。真实上游 CLI/plugin 装载、在线额度 API、真实摘要服务和人耳听感不由 fixture 测试替代。初版仅 fixture；后续用户明确授权审阅修复后合并、安装与真实接入，结果追加在下方。

### 本轮结果

- 回退测试：把原 `origin/main` 的 HookIngest.swift 放回后，ZCodeHarnessTests 两项均因 unsupported 失败；恢复实现后通过。首次测试脚手架缺 `try` 的编译错误已先修正，不把编译错误充当回归证据。
- 全量 Swift：Core 155、Audio 23、App 132，共 310 项，302 通过、8 项既有跳过、0 失败。随后针对额度边界、来源状态和接收修改补验 49 项全通过；最后收紧 DSH 事件白名单后两项接收回归再通过。
- Python 安装器 6 项通过；包含 ZCode 原生 hooks.events 容器、幂等、其他配置保留、总关闭开关保留及卸载。Node 插件验证完成、重试、相同正文不同轮次、取消/失败、不读 reasoning、超长正文、子任务隔离和离线 fail-open。
- 隔离原生 App：[native.json](native.json)。实际执行仓库 ZCode shell 转发器和 DSH 插件，各两次投递；持久收件各一条，生产 PlaybackController 经过模拟 HTTP 摘要和静音音频替身达到 played，队列清空。不是实际 ZCode/DSH runtime 装载证明。
- CUA 实际查看隔离 PID 98392 的平台列表和 ZCode 详情：ZCode Z / DeepSeek 蓝色图标可见、来源开关初始关闭；原生区域选择器、secure text field、未配置时禁用按钮、平台音色均可见。截图已在本轮工具结果显示，未保存静态截图。未输入真实或模拟 key。[本轮原生 smoke](ui-smoke.json) 与此 PID 绑定。浅色界面已看；深色未检查。
- swift build、swift test、build-app.sh 和 check-design.sh 已运行。打包有 ad-hoc 签名；旧注销器对不存在的 LaunchServices 记录报 -10814 warning，不能算编译失败；QA 使用 app-lifecycle 的独立名称/身份和退出注销。没有安装到 Applications。
- 未在真实环境验证：真实 Coding Plan API、ZCode/DSH 自身运行时生成事件、真人听感。原因是本轮只使用 fixture/内存凭据，不读取真实密钥、不安装依赖或改动用户工具配置。此范围在真实上游升级后仍需补验。

### PR #107 审阅修复

- 修复 DSH 注入名 `sessions`；原 `session` 使真实框架永远不加载插件。新增断言先失败后通过，并用已安装 0.2.0-rc.2 Cordis 与替身 sessions service 实际装载/卸载插件。
- 修复 DSH 第五个并发完成直接丢弃：并发上限 4，加 64 项等待队列；8 项突发全部交付。超出等待队列会记录不含正文的警告。
- ZCode Stop 可触发同轮续跑，改为等待 `~/.zcode/cli/db/db.sqlite` 的 `anchor.turnId`、`boundaryMessageId`、completed/no-error；取最终 text parts，排除子任务。fixture 覆盖未收口、其他轮次、最终正文和子任务。本机 runtime 0.16.9 已确认有这些字段。只支持默认数据库，等待最多 10 分钟，缺最终标记不降级播中间文本。
- 安装器改原生 process/args，并迁移旧版自身 command 条目；保留其他 hooks 和总开关。本机也支持 command，因此问题不是所有 command 都不支持。
- 额度提醒保存窗口 reset 时间；跨重启、没有观察到恢复额度、直接进入下一低额度窗口仍提醒。该回归修前失败、修后通过。
- 新全量结果：Core XCTest 157（3 跳过）、App XCTest 132（5 跳过）、Swift Testing 55+3 全通过；合计 347 项，339 通过，8 跳过，0 失败。跳过的是既有真实 Codex/Bot/Antigravity/Yobiru 和可听音频专项，未擅自启用。
- Python 6 项、Node 事件/8 项突发测试、swift build / release 打包通过。新隔离原生 PID 29004：两来源各一次持久回报、重复投递去重、模拟摘要和静音 played；见更新的 native.json。真实模型与可听播放在安装后独立验收。

## 真实接入与客户端凭据续验（2026-10-15）

- #107 squash 0cee89b 与音色菜单修复 #109（7de769d）已安装，菜单可正常展开。
- ZCode 原生 UI 测试会话 sess_f8a915bb-d488-4787-92fd-6a28b1b6d2ac，hook:turn_3e009ac4-dd41-4503-b079-5ff0685f087a 实际收件并 played，tier=milestone；最终 anchor 门禁通过。
- DSH 用真实安装版 headless profile 发起纯测试文本任务，session-d649b3a7-a72d-454e-82b0-d0446d6378fc、hook:turn:1，实际收件且 played、tier=milestone、actualVoice=gemini/Aoede/zh-CN。此前 cue 级 played 只算提示音；首次 ja-JP 配置失败不算通过。没有人工听感确认；DSH desktop profile 的真实模型任务未另跑。
- 用户在原生安全输入框保存中国区 Key 后，真实 quota/limit 返回 5 小时剩余 55%、周剩余 76%（17:18 快照，非当前固定值）。不记录 Key。
- 参考 [zcode-acp quota client](https://github.com/william0wang/zcode-acp/blob/848c1e3a2d92ede79ae6d0bf6025fb9f9f941b05/src/quota/client.ts) 与官方 ZCode aac4755 的 providerConfigRuntime schema。仅复用契约，以 Swift 实现，无新增第三方运行依赖。
- 客户端读取新增 5 项边界测试；连同 ZCode/SourceSettings 共 28 项通过，release App 构建通过。新功能没有旧实现中的对应读取方法，未声称先失败后修复；迁移旧 Key 不复活、模糊账号拒绝是行为回归约束。
- 只读核对本机 provider 元数据：旧 provider 字典为空，新 providerRules 为空。没有读取可用客户端 Key，不能宣称客户端模式真实 API 成功；已保存手动凭据继续可用。客户端无 Key 是当前数据条件，不伪造 provider 或复制手动 Key 到 ZCode。

## 登录状态复用实现

用户要求优先复用登录、保留手动 Key，验证后合并安装。本次基于 main 10676cc（保留 B/C 头像与 Gemini CLI 移除）。

- 上游契约：ZCode aac4755666d09fdcd70272fcf063c077a639015f 的 credentialCipherProvider、accountProviderCredentialService、project-access-token-client 与 bigmodelUsageQuotaProvider；已安装 3.15.3 的 bundle 同样使用 project-key-location/access_tokens。
- 调研阶段使用既有登录/既有个人项目，短期令牌及额度请求均 HTTP 200；额度当时剩余 44%/74%。客户端凭据文件前后哈希相同。不是 Sonori 安装版的新验收，安装后结果另记 PR 评论。
- 回归：testUpstreamExpiryUsesSecondsAndRejectsExpiredOrDisabled 先失败，修正 expiresAt 秒单位后通过。六项新测试含真实 AES-GCM fixture、账号/区域/项目拒绝、完整请求链、退出丢弃和错误不泄露；合计 34 项 ZCode/SourceSettings 通过。
- Release 构建成功；原生隔离 PID 49261 验收另附 PR 评论。注册清理 -10814 是未注册构建包，正式安装走生命周期入口。
- 仅个人 Coding Plan 的现有项目定位；不自动创建 key、不更改 ZCode 文件。不支持团队项目自动选择，不自动回退到手动账号。国际区只做 fixture/域名约束，未真实服务验收；听感不属于这次额度改动验收。

## 2026-10-15 · PR #116 安装后重启与真实播报补验

受验为已安装的 Sonori 0.4.1 (5)，包含 #116 squash `d47abc8ab0c6cbcaa3ca06d4408bf86cfa227dc9`；安装二进制 SHA-256 为 `e65351dddaa48b690612e5fd22a899e31d2f9fbd99558499a856ffa17f0bb72b`。以下为当日 UTC+8 快照，不代表之后的实时额度。

- **额度自动恢复**：退出日常 App 后重新启动，PID 从 66869 变为 57905，启动时间 20:16:30。未点击连接或刷新，设置页自动恢复「ZCode 登录（优先）」，20:16 显示「ZCode 已有登录 · 智谱（中国区） · 已更新」，5 小时剩余 44%、周剩余 74%。
- **手动备用与最终状态**：切换手动模式，点击「使用已保存密钥」，无需重新输入，20:17 查询成功。测试后恢复登录优先，20:18 再次成功；`zcodeQuotaUsesClient` 与 `zcodeQuotaEnabled` 均为 true。20:21 界面再次显示自动更新。
- **重启后真实播报**：在同一 PID 57905 中接收新任务，ZCode 经原生客户端既有测试会话、DeepSeek Harness 经已安装 headless profile 运行真实模型；未伪造 Hook。两条均为 `isLiveReceipt=true`、`tier=milestone`、最终 `playback=played`，是正文播放完成，不仅是提示音。收件时间（均晚于 20:16:30 重启）、会话、轮次、测试正文及实际音色见 [精简收件证据](restart-playback.json)。
- **声音与配置保留**：ZCode 实际声音为 system / `com.apple.voice.compact.zh-CN.Tingting` / zh-CN；DeepSeek Harness 为 gemini / Aoede / zh-CN。两者 rate=0.5、volume=1、allowsFallback=false。验收前后对比既有两来源 agent 的 voice/chime/milestoneRule/overridesDefaults 及完整 sourcePreferences，均一致。等待现有长回报自然播放完成，没有跳过、清空队列或改动声音设置。
- **回退测试**：本次仅补写已完成的真实验收证据，无代码修改或新失败复现；检查文档差异、相对链接与 JSON，不重复运行构建和单元测试，不把旧测试冒充本轮测试。
- **未覆盖**：电脑重启、登录过期后的重新认证、国际区、团队套餐、DSH desktop profile 的模型任务、人耳听感。上述结果只证明 App 重启、个人中国区额度查询、两家真实收件和播放完成；测试文本本身不是验证结论。无密钥、令牌或无关回报写入本记录。

## 2026-10-15 · 图标与音频更新后的真实补验

受验为当时日常 Sonori 0.4.1 (5)，PID `64200`，二进制 SHA-256 `006a740ffb6389a021835097a81e33ea1d2a16f5bd40e504e922041d0be01888`。安装包签名检查通过，ICNS 与仓库满幅图标逐字节一致，二进制符号确认包含 `AudioExecution`。本记录按实际安装二进制定位，不推断它等于记录提交时最新 main，也不冒充本轮新的 Dock 视觉验收。

- **真实额度刷新**：设置页保持「ZCode 登录（优先）」与智谱中国区；进入时已显示 21:30 自动更新，点击「刷新额度」后于 21:32 成功显示「ZCode 已有登录 · 智谱（中国区） · 已更新」，5 小时剩余 99%、周剩余 74%。这是 2026-10-15 UTC+8 快照；没有重新连接或输入 Key。本轮未切换手动模式，备用 Key 的实际查询沿用上节独立验收，不算本轮复测。
- **两家真实播报**：ZCode 在原生客户端专用测试会话发起新一轮；DSH 在已安装 headless profile 发起仅回复测试文本的真实模型任务。两者均由上游完成回报进入日常 App，`isLiveReceipt=true`、`tier=milestone`、最终 `playback=played`。DSH 收件 21:34:31，ZCode 21:34:34；会话、轮次、精确时间、实际音色及配置检查见 [本轮精简证据](post-update-live.json)。
- **实际声音**：ZCode 为 system / `com.apple.voice.compact.zh-CN.Tingting` / zh-CN，DSH 为 gemini / Aoede / zh-CN；均 rate=0.5、volume=1、allowsFallback=false。确认正文播放完成，不以提示音完成替代。
- **配置与队列**：验收前后比较完整 `sourcePreferences`、全局 `milestoneReading` 及验收前已有的两来源 agent 的 voice/chime/milestoneRule/overridesDefaults，全部一致。初始队列暂停且有 10 条待播；原生菜单自动化引用失效，用户手动点击「继续」。保留队列自然播放，未跳过或清空，测试结束用原生快捷键恢复暂停，并读回 `paused=true`。新测试会话及回报正常写入，不声称运行数据完全不变。
- **回退检查**：本轮无代码修改或新失败复现；真实安装版验证额度 API、两家模型→Hook→收件→正文播放链路。本次补文档只检查差异、相对链接、JSON 和原始证据字段，不重新构建或运行单元测试。
- **未覆盖**：本轮未重启 App/电脑，未复测手动 Key、登录过期、国际区、团队套餐、DSH desktop profile、人耳听感、音频暂停恢复/取消/重复播放的全部时序。上述结果只证明本次所跑路径未见回归。证据不含凭据、账号范围、无关回报或完整配置快照。
