# Sonori 当前交接

当前能力见 [README](../README.md)，实现约束见 [DECISIONS](DECISIONS.md)，安装见 [INSTALL](INSTALL.md)。已完成工作的细节留在 PR 与 GitHub Release。

## 版本与交付（2026-11-12 · v0.16.0）

- 开发基线：现行 Hook 脚本位于 `scripts/hooks/`；新增全对话零留存 O(1) 流式脉络读取器（`crates/sonori-ingest/src/arc.rs` / `ConversationArc`）、四要素整点新闻简讯管道与 OpenAI `gpt-5.6-luna` 默认摘要协议（`crates/sonori-audio/src/briefing.rs`）及调试态开发凭据内存隔离工作线程（`crates/sonori-app/src/credentials.rs`）。本次 `scripts/check` 通过（77 项 Rust、24 项 Swift 与离线回归）。
- DeepSeek 接入（#414，2026-11-14）：语音与试听可选海星／暗潮，摘要及静音简报使用 `deepseek-flash` 非思考模式，共用现有服务商密钥；离线门禁（81 项 Rust、24 项 Swift 及脚本回归）、打包与隔离 App 音色／摘要引擎切换通过。本机日常 `~/Applications/Sonori.app` 已从含此改动的 main 更新为 0.16.0 build 35，沿用 Apple Development 固定签名，经生命周期入口备份、安装并按登录环境启动，签名与程序逐字节比对通过。真实 DeepSeek 服务和人耳听感由用户亲自试听，尚未确认；未发布新版本。
- 阵容图标与平台范围（#418，2026-11-14）：恢复 Codex 原有 OpenAI 标志，其余四个平台使用随包原始 App 图标；Cindy 的来源、插件与接收支持已移除。81 项 Rust、25 项 Swift、180 条黄金向量及离线脚本通过，固定签名打包与隔离阵容前台图标核对通过；修复已合并，日常 App 已经生命周期入口更新并启动；未发布新版本。
- 架构与平台：全仓已完成 MSIME 式分层架构迁移，由 7-crate Rust 内核与系统桥（见 [ARCHITECTURE](ARCHITECTURE.md)）经版本化 C ABI（`include/sonori_client.h`）驱动 `platforms/macos` 原生 AppKit/SwiftUI 宿主；统一保留 5 个受支持平台（`codex`、`deepseek-harness`、`antigravity`、`grok-bot`、`herdr`）。
- 整点简讯与多轮脉络：从字节 0 流式扫描 Antigravity／Codex／DSH 全对话（单行缓冲上限 256 KiB，超长工具输出原地排水不留存），缺顶层 `cwd` 时从 `<user_information>` 或 `session_meta` 提取工作区归并说话者；即便末轮仅输入「继续」，仍保留第 1 轮立项初衷与前序阶段脉络，改写为 2 至 3 句不念原始目录名、不念平台／智能体名、无机械「快讯」前缀的自然整点简讯。
- Antigravity 逆向与全自动验收：对齐 `waitingSteps`／`ask_question` 需确认提示、`parentConversationId` 子代理过滤与 `USER_CANCELED` 取消抑制；`python3 scripts/verify-antigravity.py` 支持主仓与 git worktree 自动经 `.envrc` 加载 `OPENAI_API_KEY`，完成 `gpt-5.6-luna` 多轮整点简讯、`gpt-4o-mini-tts`（`openai:marin`）语音合成及隔离 `Sonori.app` 全链路验证。
- 发行与本机：发布公证发行版 `v0.16.0`（build 35，Developer ID 签名、Apple 公证、staple 与 Gatekeeper 通过）；正式打包门禁确保二进制零开发凭据符号。包含菜单栏自适应高度与瞬时关闭（#405、#407）及全对话流式脉络新闻简讯（#409）。
- 回报、队列和去重水位只在内存；`state.json` 保存说话者与设置（含 `summaryProvider`／`summaryForm`），加载时自动清理已下线平台。DSH／Grok Bot 监听文件新增，Herdr 订阅状态，Codex／Antigravity 走 Hook。
- 播报与静音简报：全平台仅在「会话完成或需要确认」时触发；新闻撰稿独立于音频线程，支持「语音／静音简报／语音+简报」三态切换。静音简报零 TTS 调用，提供灵动岛微章与可拖拽屏幕角落便签栈，点击便签经 `SessionLocator` 跳回原对话并转为「已跳转」留存不消失。

### 全自动验收入口（替代常规人工点按）

离线检查与服务验收分开执行；历史在线验收不代表当前提交已验证真实供应商：

```sh
scripts/check                            # Rust／Swift 测试、黄金向量与离线脚本回归
python3 scripts/verify-antigravity.py    # 默认加载 OPENAI_API_KEY：隔离 App + Antigravity 多轮 Hook + 在线 OpenAI TTS 验收
```

### 用户验收清单（按需试听）

自动化已覆盖 Hook 安装、多轮 `Stop`、`transcript_full.jsonl` 截断回查、`ask_question` 需确认提示、子代理过滤及 OpenAI `gpt-4o-mini-tts` 在线音频返回。DeepSeek 本次仅用 fixture 与内存凭据验证，日常版已安装，用户选择亲自试听：

| 项 | 防什么 | 已有证据 | 为什么必须人做 | 时间 |
|---|---|---|---|---|
| 选海星或暗潮，点「试听当前组合」听一句 | 真实 DeepSeek 服务可用，声音与停顿可接受 | 官方请求、PCM 解码、错误传递、隔离界面选声及本次日常安装／启动已验证；未调用真实 DeepSeek | 用户指定亲自试听，主观音质与物理扬声器听感需人判断 | 1 分钟 |
| 日常使用 Antigravity 或 Codex 完成一轮长回复任务时，顺便听一句日语短讯或所选人设语速／停顿是否自然 | 物理扬声器音量／语速过快，或真实 LLM 生成的日语短讯在口语断句上拗口 | `scripts/verify-antigravity.py` 已实测 `gpt-4o-mini-tts`（`openai:marin`）返回 48 KB 音频并完成隔离播放；黄金向量覆盖摘要长度与句数限制 | 物理声学自然度与主观好不好听只能由人耳判断 | 3 分钟 |

## 已知限制

- Dimble 运行时会收起本机 Sonori 铃铛；暂停 Dimble 后，日常 App 的铃铛显示、隐藏后同位置恢复及点击面板均正常。用户于 2026-11-10 明确选择保留 Dimble 当前设置，不暂停其全局隐藏；本次未查明其识别或收起 Sonori 的内部原因。

- 只播启用之后开始的 DSH 新回合；默认 `~/.dsh/sessions`、V4 格式、8192 文件／32 活动回合／16 MiB 帧／256 KiB 正文上限，其他版本不播。
- 重启清空回报与队列。Hook 去重只在进程内，重投可能再播；Codex 首轮没收到时核对其 `~/.codex/config.toml` 的 `features.codex_hooks`。
- Antigravity transcript 按 App 2.25 随附的会话记录说明与 REA 逆向结构解析：从头 O(1) 流式扫描精简 transcript（单行上限 256 KiB，超长工具输出原地排水），只对被截断的最终回复按 `step_index` 流式回查完整版；带 `parentConversationId` 的子代理、取消、出错与达到上限不播完成；末尾 `ask_question` 或载荷 `waitingSteps` 播报需确认提示。
- Grok Bot 使用 0.72.1 客户端缓存格式，只在缓存写入后播。Herdr 依赖其状态判断，只连默认本机 socket；已由 Sonori 原生接入的平台在 Herdr 里跳过。
- 未完整验证 VoiceOver 焦点顺序、注销后登录项自启、系统字号／增强对比度／减弱动态效果、胶囊切换 Space、全新 macOS 账号安装。

## 开发入口

回报收不到或没播时查 `/usr/bin/log show --predicate 'subsystem == "Sonori"' --info --last 1h`。`scripts/check` 做本地离线检查；`bash scripts/build-app.sh` 构建；`python3 scripts/verify-antigravity.py` 运行 Antigravity + OpenAI 全自动验收；`python3 scripts/app-lifecycle.py run --preview lineup` 启动隔离实例。日常安装必须带 `SONORI_SIGN_IDENTITY=auto` 构建并走生命周期安装器。
