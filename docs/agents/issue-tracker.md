# 工单：GitHub Issues

本仓库的工单与规格都在 GitHub Issues（`semantic-craft/sonori`），一律用 `gh` CLI 操作；在 clone 内运行时 `gh` 自动识别仓库。

## 常用操作

- 新建：`gh issue create --title "..." --body "..."`，多行正文用 heredoc。
- 读取：`gh issue view <number> --comments`，需要标签时加 `--json labels`。
- 列表：`gh issue list --state open --json number,title,body,labels,comments --jq '[.[] | {number, title, body, labels: [.labels[].name], comments: [.comments[].body]}]'`，按需加 `--label`、`--state`。
- 评论：`gh issue comment <number> --body "..."`
- 加／去标签：`gh issue edit <number> --add-label "..."` / `--remove-label "..."`
- 关闭：`gh issue close <number> --comment "..."`

## PR 作为需求入口

**PRs as a request surface: no.**（本仓库只有维护者自己开 PR；若日后要把外部 PR 纳入分诊队列，改为 `yes`，`/triage` 读此标记。）

设为 `yes` 时，PR 走与 issue 相同的标签与状态，用 `gh pr view/diff/comment/edit/close`；筛外部 PR 用 `gh pr list --json ...,authorAssociation`，只保留 `CONTRIBUTOR`、`FIRST_TIME_CONTRIBUTOR`、`NONE`。GitHub 的编号在 issue 与 PR 间共用，裸 `#42` 先 `gh pr view 42`，失败再 `gh issue view 42`。

## 技能里的措辞对应

- 「publish to the issue tracker」→ 新建 GitHub issue。
- 「fetch the relevant ticket」→ `gh issue view <number> --comments`。

## 本仓库约定

- 一个里程碑一个 PR，正文写 `Closes #n`；同时最多 2 个开放 PR，只 squash 合并（见根 `AGENTS.md`）。
- 验收证据写进 PR 正文，不往仓库提交截图、日志或报告。

## Wayfinding（`/wayfinder`）

- **地图**：一个带 `wayfinder:map` 标签的 issue，正文放 Notes / Decisions-so-far / Fog。
- **子票**：作为该 issue 的 GitHub sub-issue（`gh api` sub-issues 端点）；不可用时在地图正文列任务清单，子票正文首行写 `Part of #<map>`。标签 `wayfinder:<type>`（`research`/`prototype`/`grilling`/`task`）；认领后指派给执行者。
- **阻塞**：用 GitHub 原生 issue dependencies：`gh api --method POST repos/<owner>/<repo>/issues/<child>/dependencies/blocked_by -F issue_id=<blocker-db-id>`，`<blocker-db-id>` 取 `gh api repos/<owner>/<repo>/issues/<n> --jq .id`（数据库 id，不是编号或 node_id）。不可用时在子票正文首行写 `Blocked by: #<n>`。所有阻塞者关闭即解除。
- **前沿查询**：列地图的开放子票，去掉有开放阻塞者（`issue_dependencies_summary.blocked_by > 0` 或 `Blocked by` 行里仍开放的）或已指派的，按地图顺序取第一个。
- **认领**：`gh issue edit <n> --add-assignee @me`，作为会话的第一次写操作。
- **结案**：`gh issue comment <n> --body "<answer>"`，然后 `gh issue close <n>`，再把结论与链接追加到地图的 Decisions-so-far。
