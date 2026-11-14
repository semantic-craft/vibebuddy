# Sonori 交接

当前版本：`v0.17.0`（build `36`），待合并与发布收口。更早说明见 [GitHub Releases](https://github.com/semantic-craft/sonori/releases) 与 [DECISIONS.md](DECISIONS.md)。

## 版本与交付（2026-11-14 · v0.17.0）

- **全仓整理与原生运行链路收口（#421，PR #422 至 #432 已合并）**：完成 Rust 七仓边界与 C ABI、单文件行限（`.rs <= 800`、`.swift <= 500`）整理；`sonori-macos-sys` 接回 `NLLanguageRecognizer`、`AVSpeechSynthesizerDelegate` + `CFRunLoopRunInMode`、`NSURLSessionDataTask` + `AVAudioPlayerDelegate`、`NSURLSessionWebSocketTask`（Qwen/EdgeTTS）、CoreServices `FSEventStream` + 逐段 `openat(..., O_NOFOLLOW)` 与 POSIX `WakePipe` + `poll_fds`；DSH 改用 Mach-O `DshNodeZstdHelper`（`node:zlib` + 5 秒超时）；Grok Bot／Herdr／DSH／Hooks 全面取消 `is_opening`；单所有者 `resolve_delivery`、云端 TTS 失败不静默降级系统声音、每服务商单次语速缩放落地。当前经离线门禁（141 项 Rust、25 项 Swift、6 文件 169 条黄金向量、64 项脚本回归）与 mock／隔离 QA 实例验证；未连真实第三方 TTS、真实 `~/.dsh`、`Grok Bot`、`~/.config/herdr` 与人耳实听。
- **DeepSeek（#414）与品牌范围（#418）**：语音与试听提供官方 `stella`/`tide`（禁调语速），摘要与静音简报使用 `deepseek-flash` 非思考模式；当前仅支持 `codex`、`deepseek-harness`、`antigravity`、`grok-bot`、`herdr` 五平台，保留原始品牌图标并移除 Cindy。
- **整点简讯、静音简报与状态边界**：`ConversationArc` O(1) 流式脉络加 OpenAI `gpt-5.6-luna` 整点简讯；`BroadcastMode::SilentBulletin` 旁路 TTS 并支持便签点击跳回与面板自动收起；`state.json` 仅存 `DomainSettings`（schema v5），正文与 `SessionLocator` 仅驻留内存。
- **Antigravity 与发行准备**：`AntigravityDecoder` 对齐 `waitingSteps`/`ask_question` 确认提示与 `parentConversationId` 子代理过滤，`scripts/verify-antigravity.py` 提供离线 `--pipeline-fixture` 隔离 Hook 端到端检查；本分支准备 `v0.17.0`（build `36`）公证发行与日常 `~/Applications/Sonori.app` 固定签名升级，尚待发布收口（上个已发布公证版为 `v0.16.0` build 35）。

## 开放工单

- [#421](https://github.com/semantic-craft/sonori/issues/421)：全仓代码整理与原生运行链路收口（随本发行准备 PR 合并关闭）。

## 用户验收清单

| 项 | 防什么 | 已有证据 | 为什么必须人做 | 时间 |
|---|---|---|---|---|
| DeepSeek `stella`/`tide` 试听与 `deepseek-flash` 实际中文摘要播报 | 防线上鉴权、音色音质及模型真实输出偏差 | 协议、PCM/WAV 封装与 mock 门禁通过；隔离参数切换通过 | 代理不持有也不调用真实 DeepSeek 密钥，音频听感需人耳判断 | 约 3 分钟 |
| 日常多轮播报与静音简报实际听感（任选 1 个已接平台 + 1 轮真实回合） | 防真实桌面环境下人声自然度、简讯口径与跳回手感偏差 | 141 项 Rust、25 项 Swift 与隔离 QA 运行通过；`verify-antigravity.py` 离线固定桩通过 | 代理不触碰真实会话目录与日常常驻音频输出，自然度仅人耳能判 | 约 3 分钟 |

## 已知限制

- 当前版本所有验证均在离线 fixture、mock 传输或隔离 QA 实例完成；真实 `Qwen`/`OpenAI`/`DeepSeek`/`EdgeTTS` 等在线合成与真实 `~/.dsh`、`Grok Bot`、`~/.config/herdr` 数据链尚未在真机常驻环境实测。
- Antigravity 桌面 App 需要用户已在外部运行 ≥ 2.6.0（建议 ≥ 2.25.0）并安装全局 `Stop` hook 后才能在本地真实触发。
- Qwen/EdgeTTS 实时 WebSocket 流与 Herdr 断线重连在真机长时间运行下的网络抖动表现尚未做长时验证。

## 开发入口

- 验证：`env -u SONORI_DEVELOPMENT_CREDENTIALS ./scripts/check`
- 构建与日常安装：`SONORI_SIGN_IDENTITY=auto bash scripts/build-app.sh && python3 scripts/app-lifecycle.py install --apply`
- 隔离预览：`python3 scripts/app-lifecycle.py run --preview lineup`（或 `--preview onboarding`）
- Antigravity 离线隔离链路：`python3 scripts/verify-antigravity.py`
