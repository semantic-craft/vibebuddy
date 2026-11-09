/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice D (原生宿主桥与主程序启动收敛（`sonori-macos-sys` 3.6k 行与 `sonori-app` 3.1k 行瘦身）) — evidence: 87b3a0b;crates/sonori-macos-sys/src/lib.rs;crates/sonori-app/src/lib.rs;scripts/check-rust-migration.py
- Goal (**Slice E: 拔除 2.2 万行 GPUI 实验层 `crates/sonori-ui`、确立 MSIME 式纯 Rust 内核 + AppKit/SwiftUI 架构底座**): 【Context Pack: 只读 `Cargo.toml`、`crates/sonori-app/src/lib.rs`、`scripts/check-rust-migration.py`、`docs/ARCHITECTURE.md`】彻底删除 22,387 行 `crates/sonori-ui/` 及 2 份 GPUI 黄金测试集（`Tests/golden/ui_lineup_panel.json`、`Tests/golden/ui_settings_onboarding.json`），从根 `Cargo.toml` 与 `crates/sonori-app` 中移除 `gpui-kit` 和 `gpui-tray` 依赖；编写 `docs/ARCHITECTURE.md` 确立 MSIME 式「纯 Rust 内核 + 版本化 C ABI + macOS 原生 AppKit/SwiftUI 宿主」三层边界，并在 `scripts/check-rust-migration.py` 中对全仓所有 Crate 强制启用 `<800` 行硬门禁与反 GPUI 依赖门禁。
- Done means (falsifiable check): `cargo test --workspace && python3 scripts/check-rust-migration.py && scripts/pstack-relay selftest && scripts/check` 全部 `PASS`，全仓 `files_over_800=0` 且零 GPUI 依赖。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance E --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
