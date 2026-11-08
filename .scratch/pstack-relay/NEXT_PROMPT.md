/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice D (原版三栏阵容墙窗口 `LineupWall`（1180×740：左栏平台导航 + 中栏说话者列表）) — evidence: d12af9e;crates/sonori-ui/src/lineup_wall.rs;crates/sonori-ui/src/lib.rs;scripts/check-rust-migration.py
- Goal (**Slice E: 原版右侧四段手风琴声音抽屉 `LineupVoiceDrawer`（380pt 检查器）**): 【Context Pack: 只读 `docs/ORIGINAL-UI-SPEC.md` §3.3、`crates/sonori-ui/src/lineup_wall.rs`、按需查 `git show 52c4997~1:Sources/SonoriApp/LineupVoiceDrawer.swift`】新建 `crates/sonori-ui/src/voice_drawer.rs`，使用 `gpui-kit` 的 `TabBar`、`Collapsible`、`Input`、`Slider` 与 `Select` 1:1 还原 380pt 右侧检查器 `LineupVoiceDrawer`：头部（20pt `BrandTile`、名称 `Input`、`"完成"` 按钮、作用域文案、四段切换 `声音`/`播报`/`对话`/`高级`）；「声音」段的四行互斥折叠 `comboRow`（`音色` 含 `VoicePicker` 与搜索收藏、`人设`、`演绎` 含 `对比试听`、`内容`）加 `SourceBadge`、等宽数字 `语速`/`音量` 滑块、两列 `快捷预设（可选）` 填入卡、`试听与示例`；以及「播报」「对话」「高级」三段完整表单，嵌入 `LineupWall` 右栏。
- Done means (falsifiable check): `python3 scripts/check-rust-migration.py && cargo test -p sonori-ui` 全部 `PASS`，四段切换、单行互斥手风琴展开、快捷预设与试听状态测试全部通过。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance E --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
