/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice C (纯内存领域状态机完整闭环（`sonori-domain`）) — evidence: 5194020;crates/sonori-contract/src/lib.rs;crates/sonori-domain/src/lib.rs;Tests/golden/domain_state.json
- Goal (**Slice D: 系统语言检查、钥匙串队列与摘要一次重写管道（`sonori-macos-sys` + `sonori-audio`）**): 用 `objc2` / 原生绑定桥接 macOS `NLLanguageRecognizer`（含平假名去大写专名与版本号复判逻辑）和 `Security.framework` 钥匙串（工作队列限时读取、5 秒超时、测试进程默认内存替身）；在 `sonori-audio` 实现 LLM 摘要与日语简短摘要（80–120 字目标、160 字/三句上限、至多一次纯文本重写）及失败原因语音提示判定。
- Done means (falsifiable check): `python3 scripts/check-rust-migration.py && cargo test -p sonori-macos-sys -p sonori-audio` 全部 `PASS`，覆盖专名日语放行、中文误返重写及测试宿主内存凭据断言。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance D --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
