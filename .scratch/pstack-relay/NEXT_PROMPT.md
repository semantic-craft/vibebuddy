/poteto-mode
new task. Take over this repo from `docs/pstack-relay.md` and `.scratch/pstack-relay/decisions.tsv` (treat the prior trail as authoritative; do not redo finished slices).
- Last completed: Slice E (原版右侧四段手风琴声音抽屉 `LineupVoiceDrawer`（380pt 检查器）) — evidence: 4589817;crates/sonori-ui/src/voice_drawer.rs;crates/sonori-ui/src/lineup_wall.rs;crates/sonori-ui/src/lib.rs;scripts/check-rust-migration.py
- Goal (**Slice F: 原版六栏设置窗 `ShellSettingsView`、首次引导 `OnboardingView` 与异步常驻收口**): 【Context Pack: 只读 `docs/ORIGINAL-UI-SPEC.md` §3.4、`crates/sonori-ui/src/voice_drawer.rs`、`crates/sonori-app/src/lib.rs`】新建 `crates/sonori-ui/src/settings_view.rs`（820×620，左栏 170pt 固定六项：`通用`、`平台` 置顶默认音色直达 `LineupVoiceDrawer`、`声音与摘要` 9 家供应商钥匙串配置、`人设`、`播报`、`状态` 筛选胶囊与 24h 指标）与 `onboarding_view.rs`（720×620 三步首次引导）；在 `sonori-app` 接入非阻塞异步运行时（严禁主线程同步阻塞调用外部进程），打通 `python3 scripts/app-lifecycle.py run --preview lineup` 与 `--preview onboarding` 真窗渲染验收，最后重装 `~/Applications/Sonori.app` 并恢复 OpenAI + MiniMax 实时播报。
- Done means (falsifiable check): `python3 scripts/check-rust-migration.py && bash scripts/build-app.sh && python3 scripts/app-lifecycle.py run --preview lineup && python3 scripts/app-lifecycle.py run --preview onboarding && scripts/check && scripts/pstack-relay status --require-all-done` 全部 `PASS`。
- Proof to show: real command output and artifact receipt from `scripts/check` (`prove-it-works`, not 'it compiles').
- Real constraints:
  1. In your first message, restate my goal and the smallest change in plain words, then proceed immediately without waiting for confirmation (`never-block-on-the-human`).
  2. I am the product owner and do not make code or architecture choices; settle all technical forks yourself with running code or prototypes instead of asking me.
  3. Keep a decision trail in `.scratch/pstack-relay/decisions.tsv` (`show-me-your-work`).
  4. When the done check passes, run `scripts/pstack-relay advance F --evidence "<commit-or-receipt>" --copy` and end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.
