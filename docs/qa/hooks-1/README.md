# SONORI-HOOK-INGEST-1 / PR #90

2026-10-14；初始请求 `efe103d29e705b7e`，本次源退役请求 `e5a99881a4b3b21f`，在 `7a13e86` 上继续。只交同一 PR，不合并、不安装生产包、不改真实 CLI 配置、不处理本机应用卸载。

## 当前支持与边界

- 保留 Codex、Cursor、OpenCode、Gemini 的 hook 接收与安装器，以及 Antigravity 原有文件来源。移除退役来源的安装目标、适配、专属转录读取、平台入口及正向测试；仅保留拒绝旧来源的负向回归。旧用户收件数据不迁移、不删除。
- Sonori 负责接收完成回报、保留正文和需求上下文、复用摘要/朗读管线。会话仪表盘、终端跟随不迁入。
- 仅 `127.0.0.1:9876`，Bearer 鉴权。正常 App 兼容自身及旧 VibeBuddy 本机传输 token，不迁移模型凭据、偏好或收件箱；隔离 App 只读显式临时 token。
- 16 个在途、5 秒连接上限、8 KiB 头、512 KiB 请求体、256 KiB 正文；拒绝 Origin、分块、流水线、重复头、错误鉴权。端口冲突不接管服务。
- `/hook` 必须显式指定受支持的 `agent`；不再默认猜来源，也不允许载荷把不支持的来源重新标成 Cursor。生命周期及无正文 idle 返回 202；辅助旧路径仅返回空对象。
- Codex 使用真实 turn ID，与文件来源完成记录去重。Cursor 以 generation ID 识别重试，并校验受限转录正文、会话和字节位置；没有可靠转录时 422，保留原有文件轮询。
- OpenCode 插件使用本地 SDK 最近 20 条消息中的已完成 assistant 正文/ID，最多 4 个在途、SDK 3 秒、发送 2 秒。Gemini AfterAgent 用 session、timestamp、prompt_response 建立稳定 ID。
- 安装器写前备份、原子替换、幂等，卸载仅移除内容未改动的自有条目。退役目标在参数解析时拒绝，不写任何路径。命令转发器在成功或 fail-open 时均输出合法 JSON，满足 Codex Stop 契约。

## 重放

所有安装器测试仅使用临时 HOME。不要把下面命令当作改写真实配置的授权。

```sh
python3 scripts/sonori-hooks.py install --home <临时HOME> --agents codex cursor opencode gemini
python3 scripts/sonori-hooks.py uninstall --home <临时HOME> --agents codex cursor opencode gemini
swift test
python3 scripts/test-sonori-hooks.py
node scripts/test-sonori-plugin.mjs
python3 scripts/test-app-registration.py
bash scripts/test-package-distribution.sh
bash scripts/check-design.sh
bash scripts/check-performance.sh
bash scripts/build-app.sh
python3 scripts/test-hook-app.py --app dist/Sonori.app
python3 scripts/test-hook-cli.py --app dist/Sonori.app --codex <已安装Codex绝对路径>
# OpenCode 插件实测目前阻塞；下面命令会尝试并以非零状态报告超时。
python3 scripts/test-hook-cli.py --app dist/Sonori.app --codex <Codex绝对路径> --opencode <OpenCode绝对路径>
open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview
```

CLI 验收脚本使用新临时 HOME、CODEX_HOME 和 XDG 目录，干净环境以及仅允许回环 IP 的子进程网络限制。本地 SSE 服务提供固定合成文本，不访问真实模型、不加载凭据、不安装依赖。Codex 仅对脚本自己创建并检查的临时 hook 使用一次性 `--dangerously-bypass-hook-trust`，模型工具仍为 read-only；不保存或改写用户的信任设置。脚本结束仅退出其拥有的隔离 App。

`--hook-summary-preview` 只能在既有 `--ui-smoke-test --hook-preview` 隔离边界内生效：给临时收件箱设置自动入队、日语摘要和不存在凭据的测试服务。完成事件走真实接收、自动入队、PlaybackController 准备流程，在空内存凭据处失败；请求翻译使失败后不回退播原文。没有伪造摘要结果，没有另写一条模拟队列绕过接收。

## 本轮证据

- **Swift**：299 项（241 XCTest + 58 Swift Testing），291 通过、8 项真实来源/服务测试跳过、0 失败。跳过不当作通过。见 [完整输出](test-results.txt)。
- **脚本门禁**：安装器 4 项；OpenCode 离线插件契约；注册脚本 13 项；发布拒绝检查 2 项；设计检查、Shell/Python 语法和差异检查通过。注册测试首次失败是旧编译替身未创建资源 bundle，补齐 fixture 后通过，不改生产构建脚本。见 [脚本原始输出](script-gates.json)。
- **原生合成接收**：四平台分别 201/200；仓库转发器再重试仍共四条；401/403/409/422、旧来源/空来源拒绝及端口冲突均检查。来源监控关闭、自动播放关闭。见 [原生接收记录](acceptance.json)。这组是 fixture，不是真实 CLI 事件。
- **真实 Codex CLI**：已安装 0.162.1 完成独立临时会话，CLI 自行产生 Stop 事件和 turn ID，经仓库转发器进入原生 App，重试返回 201/200且仅持久化一条。正常摘要准备路径到达缺凭据错误，保留原文、无摘要、未播音频。见 [CLI 验收](cli-acceptance.json)。模型响应是本地合成 SSE，不是真实模型成功。
- **真实 OpenCode CLI**：已安装 1.18.34 在无插件、仅回环网络环境中实际完成合成响应，见 [CLI 原始事件](opencode-cli-events.jsonl)。本地插件的目录发现和显式 file URL 两种加载方式均在启动阶段超时，未获得 session.idle→插件→App 证据；根因未确认，不能以基础 CLI 成功替代插件验收。见 [边界记录](opencode-runtime.json)、[最后一次实测](opencode-plugin-attempt.json) 与 [45 秒超时](opencode-plugin-timeout.json)。没有下载依赖或放开外网重试。
- **原生 UI**：首轮 47 通过、1 跳过（宿主前台/keyWindow 不满足）；置前后独立进程 48/48 通过，0 失败/跳过。保留 [首轮](smoke-initial.json) 和 [最终检查](smoke.json)。原生阵容观察到受支持平台，退役平台已移除。
- **性能**：合成轮询、2 万条接收、双来源追加门禁通过。见 [完整输出](performance.txt)，不代表真实收件箱长期性能。
- **构建**：release 打包和 ad-hoc 验签通过，见 [构建日志](build.txt)。本轮不复制到 Applications、不重启日常实例。

## 尚未验收

OpenCode 原生插件加载及端到端；Cursor/Gemini/Antigravity 本轮真实会话；真实摘要模型成功及质量、人耳听感；生产 hook 安装、模型凭据和本机应用卸载。不存在“测试通过即已部署”的结论。

## 原始契约

- [Codex Hooks](https://learn.chatgpt.com/docs/hooks)：Stop 的 turn_id、last_assistant_message、JSON stdout 与单次 hook 信任开关。
- [Cursor Hooks](https://cursor.com/docs/hooks)：transcript_path、conversation_id/generation_id、afterAgentResponse。
- [OpenCode SDK](https://docs.opencode.ai/docs/sdk/) 与 [Providers](https://opencode.ai/docs/providers/)：完成消息和本地模型提供商。
- [Gemini Hooks](https://geminicli.com/docs/hooks/reference/)：AfterAgent prompt/prompt_response。
