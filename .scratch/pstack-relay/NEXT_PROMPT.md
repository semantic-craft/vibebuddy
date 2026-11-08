/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice F (9 大智能体平台摄取边界与 Hook 安装器（`sonori-ingest`）) — evidence: aa47307;crates/sonori-contract/src/lib.rs;crates/sonori-ingest/src/lib.rs;Tests/golden/ingest_payloads.json
- Goal (**Slice G: GPUI 阵容墙、四段折叠声音抽屉与菜单栏面板（`sonori-ui` 前半）**): 在 Slice B 已建立的 `UiShellProjection`、`WindowChrome` 与无障碍/菜单内省骨架之上，于 `crates/sonori-ui` 中实现菜单栏面板（`PanelStatus` 同源推导标题/卡片/AX 值、`MenuEmptyState` 按 `PlatformLink` 分支）、阵容墙 `LineupWall`（`⌘L`）、以及四段手风琴折叠的声音侧栏 `LineupVoiceDrawer`（声音/播报/对话/高级、快捷预设即点即用无二次确认、等宽语速音量数值）及 `gpui-component` 视图绑定。
- Done means (falsifiable check): `python3 scripts/check-rust-migration.py && cargo test -p sonori-ui` 全部 `PASS`，且隔离预览模式下阵容与声音抽屉状态投影检查全部通过。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance G --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
