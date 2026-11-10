# Sonori 当前交接

当前能力见 [README](../README.md)，实现约束见 [DECISIONS](DECISIONS.md)，安装见 [INSTALL](INSTALL.md)。已完成工作的细节留在 PR 与 GitHub Release。

## 版本与交付（2026-11-10）

- 架构与平台：全仓已完成 MSIME 式分层架构迁移，由 6-crate 纯 Rust 业务内核（`sonori-contract`、`sonori-domain`、`sonori-ingest`、`sonori-audio`、`sonori-host-api`、`sonori-app`）经版本化 C ABI（`include/sonori_client.h`）驱动 `platforms/macos` 原生 AppKit/SwiftUI 宿主；按最新产品决策下线 `ZCode`、`Claude Code` 与 `Grok Build`，全仓统一保留 6 个受支持平台（`cindy`、`codex`、`deepseek-harness`、`antigravity`、`grok-bot`、`herdr`）。59 项 Rust 测试、11 项原生 Swift 宿主测试、6 份黄金测试集（180 条向量）与隔离真窗预览全绿。
- Antigravity 逆向与全自动验收：已完成 `/Applications/Antigravity.app` 的 REA 逆向分析（`app.asar` + `bin/language_server` 内嵌 Hub UI `extracted_hub_ui/main.js`），对齐 `waitingSteps`／`ask_question` 需确认提示、`parentConversationId` 子代理过滤与 `USER_CANCELED` 取消抑制；新增 `python3 scripts/verify-antigravity.py`，默认经 `.envrc` 加载本机 `OPENAI_API_KEY` 完成 `gpt-4o-mini-tts`（`openai:marin`）在线语音合成及隔离 `Sonori.app` 多轮 Hook + `transcript_full.jsonl` 回退全链路自动验证。
- 本机：2026-11-10 已将含菜单栏铃铛恢复修复的版本更新到 `~/Applications/Sonori.app`（0.14.0 build 33），沿用 Apple Development 固定签名；安装后程序与本次构建逐字节一致，安装器按登录环境启动并核对环境变量名。日常 App 的实际菜单栏截图、隐藏后恢复及点击面板均通过，图标开关保持开启；本次未主动测试语音服务。
- 回报、队列和去重水位只在内存；`state.json` 保存说话者与设置，加载时自动清理已下线平台（`claude-code`、`zcode`、`grok-build`、`cursor`、`opencode`）。DSH／Grok Bot 监听文件新增，Herdr 订阅状态，Codex／Antigravity／Cindy 走 Hook。
- 本机声音：设置 › 声音与摘要里 OpenAI 已连接；Antigravity 平台默认设为 OpenAI marin，系统日志 `Playback` 与 `scripts/verify-antigravity.py` 已确认 `openai:marin` 在线合成与播报闭环。
- 播报与摘要：全平台取消回合开始音与新会话开场介绍，对齐 Antigravity 仅在「会话完成或需要确认」时播报（Codex `Stop`／`PermissionRequest`、官方 DSH `Stop`／`turn/end`／`approval/asked`、Antigravity `Stop`／`waitingSteps`+`ask_question`）；平时 0 后台轮询开销，仅在 `Stop` 钩子触发瞬间单次读取对应会话记录尾部（Codex `rollout-*.jsonl`、官方 DSH `~/.dsh/sessions/*.v4.jsonl.zstd`、Antigravity `transcript.jsonl`），提取回合三要素（项目名、用户指令、执行动作与最终结果），由指定摘要模型 API 生成两句话内的新闻播报式摘要（最多 2 句）。

### 全自动验收入口（替代常规人工点按）

所有平台变更、Antigravity 多轮对话／工具调用／截断回退／`waitingSteps` 需确认／子代理抑制及默认 OpenAI `marin` 语音合成均已由脚本全自动覆盖：

```sh
scripts/check                            # 架构门禁 + 59 项 Rust 测试 + 180 条黄金向量 + 离线脚本回归
python3 scripts/verify-antigravity.py    # 默认加载 OPENAI_API_KEY：隔离 App + Antigravity 多轮 Hook + 在线 OpenAI TTS 验收
python3 scripts/verify-cindy.py          # 真实 Cindy 插件 worker + 隔离 Sonori HTTP 接收与播放闭环
```

### 用户验收清单（仅剩物理声学听感，约 3 分钟）

自动化已覆盖 Hook 安装、多轮 `PreInvocation`／`Stop`、`transcript_full.jsonl` 截断回查、`ask_question` 需确认提示、子代理过滤及 OpenAI `gpt-4o-mini-tts` 在线音频返回；仅剩物理扬声器听感由人耳按需确认：

| 项 | 防什么 | 已有证据 | 为什么必须人做 | 时间 |
|---|---|---|---|---|
| 日常使用 Antigravity 或 Codex 完成一轮长回复任务时，顺便听一句日语短讯或所选人设语速／停顿是否自然 | 物理扬声器音量／语速过快，或真实 LLM 生成的日语短讯在口语断句上拗口 | `scripts/verify-antigravity.py` 已实测 `gpt-4o-mini-tts`（`openai:marin`）返回 48 KB 音频并完成隔离播放；180 条黄金向量已覆盖日语 80–160 字与三句上限 | 物理声学自然度与主观好不好听只能由人耳判断 | 3 分钟 |

## 已知限制

- Dimble 运行时会收起本机 Sonori 铃铛；暂停 Dimble 后，日常 App 的铃铛显示、隐藏后同位置恢复及点击面板均正常。用户于 2026-11-10 明确选择保留 Dimble 当前设置，不暂停其全局隐藏；本次未查明其识别或收起 Sonori 的内部原因。

- 只播启用之后开始的 DSH 新回合；默认 `~/.dsh/sessions`、V4 格式、8192 文件／32 活动回合／16 MiB 帧／256 KiB 正文上限，其他版本不播。
- 重启清空回报与队列。Hook 去重只在进程内，重投可能再播；Codex 首轮没收到时核对其 `~/.codex/config.toml` 的 `features.codex_hooks`。
- Antigravity transcript 按 App 2.25 随附的会话记录说明与 REA 逆向结构解析：先读精简 transcript 尾部 1 MiB，只对被截断的回复按 `step_index` 回查完整版；带 `parentConversationId` 的子代理、取消、出错与达到上限不播完成；末尾 `ask_question` 或载荷 `waitingSteps` 播报需确认提示。
- Grok Bot 使用 0.72.1 客户端缓存格式，只在缓存写入后播。Herdr 依赖其状态判断，只连默认本机 socket；已由 Sonori 原生接入的平台在 Herdr 里跳过。
- 未完整验证 VoiceOver 焦点顺序、注销后登录项自启、系统字号／增强对比度／减弱动态效果、胶囊切换 Space、全新 macOS 账号安装。

## 开发入口

回报收不到或没播时查 `/usr/bin/log show --predicate 'subsystem == "Sonori"' --info --last 1h`。`scripts/check` 做本地离线检查；`bash scripts/build-app.sh` 构建；`python3 scripts/verify-antigravity.py` 运行 Antigravity + OpenAI 全自动验收；`python3 scripts/app-lifecycle.py run --preview lineup` 启动隔离实例。日常安装必须带 `SONORI_SIGN_IDENTITY=auto` 构建并走生命周期安装器。
