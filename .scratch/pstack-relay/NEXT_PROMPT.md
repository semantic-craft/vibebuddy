/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: None (starting first slice)
- Goal (**Slice A: 门禁棘轮解绑、死脚本清理与单文件行数硬门禁就位**): 【Context Pack: 只读 `scripts/check-rust-migration.py`、`scripts/check`、`scripts/build-app.sh`】升级 `scripts/check-rust-migration.py`（解除对 `LineupWallSnapshot`、`VoiceDrawerSnapshot`、`h_resizable` 等过渡符号的死锁以及禁止删除冗余测试的死棘轮，保留架构依赖边界与反 WebView/curl 静态扫描，并新增 per-crate 单文件 `<800` 行预算检查门禁）；清理仓库残存的旧 Swift/过渡脚本（删除 `scripts/generate-app-icon.swift`、`scripts/check-design.sh`、`scripts/build-development-app.sh`、`scripts/run-development.sh`、`scripts/inbox_snapshot.py` 及 `scripts/build-app.sh` 中第 32–37 行的旧 Swift SPM `.bundle` 复制循环）。
- Done means (falsifiable check): `python3 scripts/check-rust-migration.py && scripts/pstack-relay selftest && scripts/check` 全部 `PASS`。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance A --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
