/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice A (门禁棘轮解绑、死脚本清理与单文件行数硬门禁就位) — evidence: f734928;scripts/check-rust-migration.py;scripts/check;scripts/build-app.sh
- Goal (**Slice B: 契约与领域层破旧立新（`sonori-contract` + `sonori-domain` 纯净化与子模块拆分）**): 【Context Pack: 只读 `crates/sonori-contract/src/lib.rs`、`crates/sonori-domain/src/lib.rs`、`Tests/golden/domain_invariants.json`、`Tests/golden/domain_state.json`】在 `sonori-domain` 中彻底删除 `LegacySqliteDump`、`load_or_migrate`、`is_retired_platform`（`yobiru`/`grok-bot-cache`/`kimi-cli`/`cursor`/`opencode`）、`normalize_source_id` 旧别名、`speakers_serde` 异构列表回退与 `unify_platform_voices` 一次性迁移标志；在 `sonori-contract` 中扩展富快照 `AppStoreSnapshot`（直接携带说话者、音色解析、平台连接与设置状态），将 `sonori-contract`（拆分为 `platforms.rs`、`providers.rs`、`intents.rs`、`lib.rs`）与 `sonori-domain`（拆分为 `settings.rs`、`speaker.rs`、`reducer.rs`、`lib.rs`）全部拆分为 `<500` 行的纯净子模块，并在 `scripts/check-rust-migration.py` 中对这两个 Crate 启用 `<800` 行硬门禁。
- Done means (falsifiable check): `cargo test -p sonori-contract -p sonori-domain && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，且 `crates/sonori-contract` 与 `crates/sonori-domain` 下无任何文件超过 600 行。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance B --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
