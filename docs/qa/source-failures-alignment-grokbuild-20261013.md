# 来源失败、阵容对齐与 Grok Build 接入（2026-10-13）

## 根因（Helios 真实数据，只读核对）

- **Cursor「出错」**：本机 13 个 `~/.cursor/projects/*/agent-transcripts/*/*.jsonl` 全部以 `{"type":"turn_ended","status":"success"}` 结尾。该行无 `role`，`CursorSource.parse` 抛 `malformed`，唯一一条 Cursor 连接永久 `.failed`。
- **Codex「出错」**：550 条连接中 5 条 Codex 路径已不存在，同名文件在 `~/.codex/archived_sessions/`（Codex 归档会话时移动文件）。ENOENT 只清基线不处理连接，每次轮询都 `.failed`；平台汇总规则「任一 failed → 出错」把 203 条正常连接一起标红。
- **对齐**：工作区文件夹行用 16pt SF Symbol + 系统默认 inset，成员行用 28pt 品牌块 + 自定义 inset + 底部 4pt padding；名字与尾部时间无固定宽度。

## 修复

- Cursor：无 `role` 的行跳过；末尾 `turn_ended` 视为本轮结束（无需等静止 30 秒）；报告 ID 只数消息行，标记晚到不产生重复朗读。
- Codex：读取 ENOENT 时按文件名查 `~/.codex/archived_sessions/`，找到则原地改写连接路径；找不到标为新状态 `.ended`（会话已结束），不再 `.failed`。
- 汇总：`PlatformHealth` — 仅当没有任何可用连接时才「出错」；否则「已连接 · N 条异常」。失败文案带错误类型（不含路径或内容）。
- 对齐：文件夹行与成员行同用 20pt（`tileInline`）图标格、同一 `rowInsets`，去掉底部 padding；名字 `maxWidth`+leading+单行；规则图标与时间为固定宽度尾列（时间 `monospacedDigit`，「暂无回报」改 meta 字号）。
- 新平台 Grok Build（kind `grok-build`），见下节。

## Grok Build 本机数据格式

`grok` 位于 `~/.grok/bin/grok`。会话：`~/.grok/sessions/<百分号编码的 cwd>/<UUIDv7 会话 id>/`，含 `chat_history.jsonl`、`summary.json`、`events.jsonl`、`updates.jsonl` 等；另有 `session_search.sqlite`。Sonori 只读 `chat_history.jsonl` 与 `summary.json`。

`chat_history.jsonl` 每行有 `type`：`system`、`user`（`content` 数组；`synthetic_reason` 表示注入提醒，`prompt_index` 表示真实请求）、`reasoning`（加密内容，忽略）、`assistant`（`content` 字符串，可选 `tool_calls`）、`tool_result`。行内无时间戳；会话 id 为 UUIDv7，取其毫秒时间作稳定的 `occurredAt`。最后一条对话行是无工具调用、有正文的 `assistant` 即本轮结束。未知类型跳过。

## 验证

- 修前复现（临时 main worktree，加入同样 fixture）：`testReadAcceptsTranscriptEndingWithTurnEnded` 失败 `threw error "malformed"`；Codex 归档用例失败 `failed("来源暂不可用或无法保存，请检查文件及访问权限")`。
- 修后：`swift build`、`swift test` 全部通过；`scripts/check-design.sh` 通过。
- 真实 App 重启后的状态与截图见 PR 描述。
