/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice C (摄取层与音频引擎破旧立新（`sonori-ingest` 4.3k 行与 `sonori-audio` 4.0k 行拆解瘦身）) — evidence: 5ddbd8c;crates/sonori-ingest/src/lib.rs;crates/sonori-audio/src/lib.rs;scripts/check-rust-migration.py
- Goal (**Slice D: 原生宿主桥与主程序启动收敛（`sonori-macos-sys` 3.6k 行与 `sonori-app` 3.1k 行瘦身）**): 【Context Pack: 只读 `crates/sonori-macos-sys/src/lib.rs`、`crates/sonori-app/src/lib.rs`、`Tests/golden/host_smoke_invariants.json`】将 `sonori-macos-sys` 的 3,606 行单文件按原生职责拆分为 `<650` 行的子模块（`appkit.rs`、`keychain.rs`、`speech.rs`、`language.rs`、`http.rs`、`capsule.rs`、`isolation.rs`），精简无头模拟桩；在 `sonori-app` 中将本机 `~/Library/Application Support/Sonori/state.json` 一次性迁移落盘为规范 Rust `DomainSettings` JSON 后，彻底删除 548 行 `SwiftV5StateBootstrap` 多态兼容解析器，并将 `sonori-app` 拆分为 `<700` 行的子模块（`bootstrap.rs`、`runtime.rs`、`session.rs`、`smoke.rs`、`cli.rs`），在 `scripts/check-rust-migration.py` 中对 `sonori-macos-sys` 与 `sonori-app` 启用 `<800` 行硬门禁。
- Done means (falsifiable check): `cargo test -p sonori-macos-sys -p sonori-app && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，且 `crates/sonori-macos-sys` 与 `crates/sonori-app` 下无任何文件超过 800 行。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance D --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
