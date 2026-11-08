/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice C (原版 300pt 菜单栏面板 `MenuBarPanel`、托盘铃铛挂载与顶部悬浮胶囊 `CapsulePanel`) — evidence: 6024b06;crates/sonori-macos-sys/src/lib.rs;crates/sonori-ui/src/menu_panel.rs;crates/sonori-ui/src/lib.rs;scripts/check-rust-migration.py
- Goal (**Slice D: 原版三栏阵容墙窗口 `LineupWall`（1180×740：左栏平台导航 + 中栏说话者列表）**): 【Context Pack: 只读 `docs/ORIGINAL-UI-SPEC.md` §3.2、`crates/sonori-ui/src/theme.rs`、`crates/sonori-ui/src/brand.rs`、按需查 `git show 52c4997~1:Sources/SonoriApp/LineupWall.swift`】新建 `crates/sonori-ui/src/lineup_wall.rs`，使用 `gpui_kit::component::resizable::h_resizable`、`Sidebar`、`List`、`TabBar`、`Tag::outline()` 与 `Switch` 1:1 还原 1180×740 的 `"阵容"` 窗口：左栏 280pt（`setupProgress` 进度卡、`"全部"`、9 大平台 28pt `BrandTile` 行与绿点状态、`"我的分组"`）；中栏（统一工具栏含 220pt `"搜索说话者或音色"` 与 `"新建分组…"`，`lifecycleBar` 含 `使用中`/`不活跃` 计数分段与队列状态，按平台分组的说话者行含 20pt `BrandTile`、继承音色芯片、规则图标、64pt 时间列、试听按钮与行尾独立静音 `Switch`）。
- Done means (falsifiable check): `python3 scripts/check-rust-migration.py && cargo test -p sonori-ui` 全部 `PASS`，三栏布局、筛选、分组与行内静音切换测试通过。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance D --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
