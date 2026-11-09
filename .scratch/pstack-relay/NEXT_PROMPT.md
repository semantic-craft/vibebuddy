/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice B (契约与领域层破旧立新（`sonori-contract` + `sonori-domain` 纯净化与子模块拆分）) — evidence: a60ebf1;crates/sonori-contract/src/lib.rs;crates/sonori-domain/src/lib.rs;scripts/check-rust-migration.py
- Goal (**Slice C: 摄取层与音频引擎破旧立新（`sonori-ingest` 4.3k 行与 `sonori-audio` 4.0k 行拆解瘦身）**): 【Context Pack: 只读 `crates/sonori-ingest/src/lib.rs`、`crates/sonori-audio/src/lib.rs`】在 `sonori-ingest` 中彻底删除 `LegacyPlatformId`（`Gemini`/`Cursor`/`OpenCode` 退役钩子清理）、`OPENCODE_RETIRED_PLUGIN_DIGESTS` 与旧版 ZCode 钩子命令迁移分支，将 4,274 行单文件拆分为 `<550` 行的子模块（`types.rs`、`http.rs`、`webhooks/`、`dsh.rs`、`feeds.rs`、`installer.rs`）；在 `sonori-audio` 中将 4,029 行单文件拆分为 `<600` 行的子模块（`codec.rs`、`summary.rs`、`notices.rs`、`providers/{mod,edge,wire}.rs`、`queue.rs`、`session.rs`），统一 SHA-256/Base64/Hex 基础编解码原语，并在 `scripts/check-rust-migration.py` 中对 `sonori-ingest` 与 `sonori-audio` 启用 `<800` 行硬门禁。
- Done means (falsifiable check): `cargo test -p sonori-ingest -p sonori-audio && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，且 `crates/sonori-ingest` 与 `crates/sonori-audio` 下无任何文件超过 800 行。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance C --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
