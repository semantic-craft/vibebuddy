/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice E (拔除 2.2 万行 GPUI 实验层 `crates/sonori-ui`、确立 MSIME 式纯 Rust 内核 + AppKit/SwiftUI 架构底座) — evidence: 44a11b2;docs/ARCHITECTURE.md;Cargo.toml;scripts/check-rust-migration.py
- Goal (**Slice F: 新建 `crates/sonori-host-api` 版本化 C ABI（`include/sonori_client.h`）与带代次（`revision`）工作台快照投影**): 【Context Pack: 只读 `docs/ARCHITECTURE.md`、`crates/sonori-contract/src/lib.rs`、`crates/sonori-app/src/session.rs`、`crates/sonori-app/src/smoke.rs`】参照 `metasequoiaime/msime` 与 `kotone-host-api` 模式新建 `crates/sonori-host-api`（产出 `rlib` + `staticlib` `libsonori_host_api.a` 与头文件 `crates/sonori-host-api/include/sonori_client.h`），导出版本协商（`sonori_host_api_version`）、不透明句柄生命周期（`sonori_runtime_create_with_cli_json` / `sonori_runtime_destroy`）、单调代次轮询（`sonori_runtime_poll_revision`）、全量工作台快照投影（`sonori_runtime_snapshot_json`，一次给出菜单栏五态铃铛、正在播报、最近 3 条回报、阵容墙说话者卡片、四段折叠抽屉状态、设置窗六栏状态与首次引导三步状态）、用户意图派发（`sonori_runtime_dispatch_intent_json`）与密钥保险箱操作（`sonori_runtime_credential_action_json`），并附带 C ABI 往返与代次推进集成测试。
- Done means (falsifiable check): `cargo test --workspace && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，`crates/sonori-host-api/include/sonori_client.h` 存在且 `crates/` 下所有 `.rs` 文件 `<800` 行。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance F --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
