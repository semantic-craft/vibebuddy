# SONORI-HOOK-INGEST-1

2026-10-14；tracked request `efe103d29e705b7e`，基于 main `7ee1f2a`。只交 PR，不合并、不安装，不改已恢复的真实 CLI 配置。

## 产品取舍

Sonori 继续承担「接收完成回报 → 保留需求上下文与最终正文 → 既有摘要/朗读管线」。VibeBuddy 会话监控、终端跟随和任务仪表盘不迁入。删掉多余 App 不等于删掉用户依赖的接收功能；旧命令 hook 可继续向同一端口发送。

## 接收契约与边界

- 仅 `127.0.0.1:9876`，Bearer 鉴权。正常 App 使用自身 `hook-token`，存在旧 VibeBuddy 本机传输 token 时兼容它；不迁移旧偏好、收件箱、模型凭据或钥匙串。隔离 App 只读取显式指定的临时 token，绝不读取旧 token。
- 16 个在途连接、5 秒连接上限、8 KiB 请求头、512 KiB 请求体、256 KiB 最终正文；拒绝 Origin、分块传输、流水线、重复头和错误鉴权。端口冲突显示不可用，不接管其他服务。
- 生命周期/工具事件和旧 OpenCode 无正文的 idle 仅返回 202；辅助 `/terminal`、`/statusline`、`/cursor-followup` 返回空对象，不触发会话仪表盘或伪造 followup。
- Claude Stop 支持直接正文与稳定 ID；旧载荷只有 transcript_path 时，仅尾读该 session 在 `.claude/projects` 下的常规 JSONL，最多 256 KiB，拒绝软链接和越界。
- Codex 复用 turn_id，与文件来源完成记录去重。Cursor 用 generation_id 识别重试，并核对 `.cursor/projects/.../agent-transcripts/<UUID>/<UUID>.jsonl` 的正文、session 和字节位置 ID；无有效转录路径或转录未同步时返回 422，保留现有文件轮询作为后续接收路径。不会仅凭相同文本或相近时间合并不同完成事件。
- OpenCode 新插件从本地 SDK 读取最近 20 条消息中的已完成 assistant 正文/ID，上下文取 user 文本；最多 4 个在途、SDK 3 秒、发送 2 秒。旧插件保留，但其无正文 idle 不构成完成回报。
- Gemini AfterAgent 使用 prompt_response、prompt、session 与 timestamp，建立稳定 ID。支持已实现，证据是官方契约 fixture，未启动真实 Gemini CLI。
- 新 hook 平台不会扫描目录；仅接受有本机传输 token 的主动推送，平台停用/已断开身份仍拒绝接收。摘要和语音复用已有 Report 管线；本次没有调用真实模型或播放真实音频。

## 安装与卸载

从仓库根目录运行（本轮**仅在临时 home 验证**）：

```sh
python3 scripts/sonori-hooks.py install --agents claude codex cursor opencode gemini
python3 scripts/sonori-hooks.py uninstall --agents claude codex cursor opencode gemini
```

`--home <临时目录>` 用于隔离验收。CLI 不启动 App/CLI。写前检查现有内容、0600 备份、原子替换；重复安装不追加 hook/备份，卸载只移除内容仍与本版本完全一致的 Sonori 条目，保留用户改过的条目、第三方 hook 与 VibeBuddy 插件。token 与转发脚本留存，卸载不触碰用户历史。OpenCode 已修改的 sonori.js 保留并报告失败。不要把安装成功当作接收已验收。

## 验证

```sh
swift test
python3 scripts/test-sonori-hooks.py
node scripts/test-sonori-plugin.mjs
bash scripts/check-design.sh
bash scripts/check-performance.sh
bash scripts/build-app.sh
python3 scripts/test-hook-app.py --app dist/Sonori.app \
  --legacy-forwarder "$HOME/Library/Application Support/vibebuddy/bin/vibebuddy-forward.sh"
open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview
```

原生验收脚本先确认端口空闲，自动创建私有临时目录；只向隔离 App 发送合成数据。`--keep-open` 留下该实例供 GUI 检查，之后必须按记录 PID 退出。

- 全量 Swift 测试 300 项：292 通过、8 项真实来源/服务测试按默认跳过，0 失败；跳过不当作通过。
- 安装器 3 项通过（五平台、幂等、保留修改/第三方、并发变化检测、软链接拒绝），OpenCode 离线契约通过，设计检查通过。
- 原生 App：现有 Claude bash 脚本以干净环境和临时 token 发送两次，收件箱仅一条；其余四平台分别 201/200。最终五条正文在 v4 manifest 引用的正文文件中，队列为零；来源监控关闭、自动播放关闭。401/403/409/422 拒绝分别验证。第二个隔离 App 遇到端口冲突失败，首个继续返回去重成功。实际 PID 和结果见 [原生接收记录](acceptance.json)。
- [GUI 历史截图](history.png) 与 [AX 文本](history-ax.txt) 来自当前工作区隔离 App，展示五条 synthetic 回报、未读/未播；不是 Core harness 截图。
- 性能门禁：300 文件、30 次轮询 CPU 0.349 秒（<1 秒），p95 13.9 ms（<100 ms）；2 万条双来源追加 2.802 秒、缺失 0；2 万条收件 1.623 秒、写入 24,229,554 bytes（<40 MB），保留最新 2000 条。均为合成负载，不代表真实 inbox 长时性能。
- 独立 UI 冒烟 PID 87990：48/48 passed，0 failed/0 skipped；[原始检查](smoke.json)。Hook 原生验收 PID 87051 与此进程分开。两者及冲突实例均已结束；9876 无监听，原有 Applications 进程 PID 87900 仍在运行。
- 发布构建与 ad-hoc 签名验证成功；现有构建脚本的 LaunchServices 清理返回 `-10814`，属于注册清理警告，未宣称注册验收通过；App 实际隔离启动成功。

原生测试捕获了单元测试原先未覆盖的 `/private/var` 与 `/var` 根路径差异：来源目录创建前保留 private 前缀，文件路径随后被 Foundation 标准化。先新增能失败的回归用例，再统一根和文件的标准化，保留软链接/边界检查；原生五平台链路复验通过。

## 未做的验收

真实 Claude/Codex/Cursor/OpenCode/Gemini 会话与真实用户 hook 配置未运行/改写；现有 Claude 脚本只接收合成 stdin。未读取真实来源、旧传输 token、模型凭据或正式收件箱。未验证真实模型摘要质量或人耳听感。没有替换 Applications 中的 App，也没有新增会话仪表盘。

## 契约来源

- [Cursor 官方 Hooks](https://cursor.com/docs/hooks)：公共载荷 transcript_path、conversation_id/generation_id 与 afterAgentResponse。
- [OpenCode 官方 SDK](https://docs.opencode.ai/docs/sdk/)：session.messages 的 Message/Part 返回结构。
- [Gemini CLI 官方 Hooks](https://geminicli.com/docs/hooks/reference/)：AfterAgent prompt/prompt_response。
