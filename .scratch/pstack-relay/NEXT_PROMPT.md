/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice D (原生宿主桥与主程序启动收敛（`sonori-macos-sys` 3.6k 行与 `sonori-app` 3.1k 行瘦身）) — evidence: 87b3a0b;crates/sonori-macos-sys/src/lib.rs;crates/sonori-app/src/lib.rs;scripts/check-rust-migration.py
- Goal (**Slice E: 拔除 12,000 行无头 UI 阴影层与 `sonori-ui` 全模块 `<800` 行模块化**): 【Context Pack: 只读 `crates/sonori-ui/src/lib.rs`、`crates/sonori-ui/src/menu_panel.rs`、`crates/sonori-ui/src/lineup_wall.rs`、`crates/sonori-ui/src/voice_drawer.rs`、`crates/sonori-ui/src/settings_view.rs`、`crates/sonori-ui/src/onboarding_view.rs`】彻底拔除 `crates/sonori-ui/src/lib.rs` 中 4,153 行的 Phase-1 无头 `AccessibilityNode` 虚拟树、`GpuiComponentBinding` 以及 `lineup_wall.rs`（387 行 `build_ax_tree`）和 `voice_drawer.rs`（600 行 `build_full_ax_tree`）中的合成 AX 树构建代码；将五大 GPUI 视图（`menu_panel`、`lineup_wall`、`voice_drawer`、`settings_view`、`onboarding_view`）与 `brand` 按状态/视图/组件拆分为全部 `<800` 行的清晰子模块，更新 `Tests/golden/ui_*.json` 为直接验证视图状态模型的测试，并在 `scripts/check-rust-migration.py` 中对全仓所有 7 个 Crate 强制启用 `<800` 行硬门禁。
- Done means (falsifiable check): `cargo test --workspace && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，且 `crates/` 下没有任何 `.rs` 文件超过 800 行。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance E --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
