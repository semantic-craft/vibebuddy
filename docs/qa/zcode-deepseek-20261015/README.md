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

ZCode 额度：在来源 → ZCode → Coding Plan 额度，选择智谱中国区或 Z.ai 国际区，通过安全输入框保存该区 Coding Plan API Key。两个区域的钥匙串身份隔离，不借用其他 App 密钥。保存并刷新即启用额度连接；额度连接独立于回报接收开关，可用「断开额度」停止并移除两区保存的额度密钥。按 5 分钟轮询，分别显示剩余与重置时间；每窗口低于 10% 提醒一次，恢复到至少 10% 或重置时间进入新窗口后重新武装。勿扰时不出声。不调用重置、购买或充值接口。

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
