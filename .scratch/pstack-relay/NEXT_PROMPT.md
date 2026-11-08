/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice D (系统语言检查、钥匙串队列与摘要一次重写管道（`sonori-macos-sys` + `sonori-audio`）) — evidence: d22c1f3;crates/sonori-contract/src/lib.rs;crates/sonori-macos-sys/src/lib.rs;crates/sonori-audio/src/lib.rs;Tests/golden/language_keychain_summary.json
- Goal (**Slice E: 多供应商 TTS 合成与连续 PCM 播放引擎（`sonori-audio`）**): 在 `crates/sonori-audio` 实现 9 大语音供应商（OpenAI、Gemini、MiniMax、千问、Doubao、Grok、MiMo、DeepSeek、Edge TTS `Sec-MS-GEC`）及 macOS `AVSpeechSynthesizer` 系统声音合成器；建立基于连续 PCM 缓冲区的播放队列与 `GenerationId` 代数取消机制，消除分块合成段间停顿（`#188`）。
- Done means (falsifiable check): `python3 scripts/check-rust-migration.py && cargo test -p sonori-audio` 全部 `PASS`，验证分块连续入队、代数取消抢占、备用声音串行回退与拒播提示句合成。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance E --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
