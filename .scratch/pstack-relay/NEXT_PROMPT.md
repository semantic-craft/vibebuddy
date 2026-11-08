/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice E (多供应商 TTS 合成与连续 PCM 播放引擎（`sonori-audio`）) — evidence: c916ffe;crates/sonori-contract/src/lib.rs;crates/sonori-macos-sys/src/lib.rs;crates/sonori-audio/src/lib.rs;Tests/golden/tts_playback_queue.json
- Goal (**Slice F: 9 大智能体平台摄取边界与 Hook 安装器（`sonori-ingest`）**): 导出 9 大平台（Cindy、Claude Code、Codex、DeepSeek Harness V4 `zstd` 增量帧、Antigravity 精简/完整双轨 JSONL 回查、Grok Build、ZCode `turnId`/`stop_hook_active`、Grok Bot base32 缓存监听、Herdr Unix Socket 状态订阅）的 Golden 载荷测试集（`tests/golden/ingest_payloads.json`），并在 `crates/sonori-ingest` 实现全部解码器、Loopback `/hook` HTTP 接收端与隔离 Home Hook 安装卸载器。
- Done means (falsifiable check): `python3 scripts/check-rust-migration.py && cargo test -p sonori-ingest` 全部 `PASS`，100% 跑通 9 大平台的正常、重复、取消/子代理过滤与坏数据容错 Golden 向量。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance F --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
