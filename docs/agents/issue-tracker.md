# 工单：GitHub Issues

本仓库的需求工单在 GitHub Issues（`semantic-craft/sonori`），一律用 `gh` CLI 操作；在仓库内运行时 `gh` 自动识别仓库。

现行设计规格见 [DESIGN-SPEC](../DESIGN-SPEC.md)，交付状态见 [HANDOFF](../HANDOFF.md)。

## 常用操作

- 新建：`gh issue create --title "..." --body "..."`，多行正文先写入临时文件，再用 `--body-file <文件>` 提交，用完删除。
- 读取：`gh issue view <number> --comments`，需要标签时加 `--json labels`。
- 列表：`gh issue list --state open --json number,title,body,labels,comments --jq '[.[] | {number, title, body, labels: [.labels[].name], comments: [.comments[].body]}]'`，按需加 `--label`、`--state`。
- 评论：`gh issue comment <number> --body "..."`
- 加／去标签：`gh issue edit <number> --add-label "..."` / `--remove-label "..."`
- 关闭：`gh issue close <number> --comment "..."`

## 技能里的措辞对应

- 「publish to the issue tracker」→ 新建 GitHub issue。
- 「fetch the relevant ticket」→ `gh issue view <number> --comments`。

## 本仓库约定

- 一个里程碑一个 PR，正文写 `Closes #n`；同时最多 2 个开放 PR，只 squash 合并（见根 `AGENTS.md`）。
- 验收证据写进 PR 正文，不往仓库提交截图、日志或报告。
