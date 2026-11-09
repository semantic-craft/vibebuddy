# PStack 接力队列（第一性原理彻底重构：零兼容包袱、单实体 GPUI 直连与全模块 <800 行精简架构）

本文件是 PStack 跨对话自动接力的唯一全景队列（对应 Lauren Tan `pstack` 的 `figure-it-out`、`sequence-verifiable-units` 与 `Session pickup`）。
只维护每个对话切片（Slice）的**用户可感知效果（Outcome）**、**最佳上下文包（Context Pack）**与**可证伪验收条件（Done Predicate）**。

- 总目标：彻底抛弃对旧版 Swift `UserDefaults` / `state.json` 异构 Schema、SQLite 迁移、退役平台（`yobiru`、`grok-bot-cache`、`kimi-cli`、`cursor`、`opencode`、旧版 `gemini` 钩子）以及过渡期无头 AX 投影层（`UiShellProjection`、`AccessibilityNode`、`SmokeRunner::TABLE`、`HostShellMachine`）的向后兼容，从第一性原理出发将全仓 40,200 行代码压缩至 ~14,500 行纯净 Rust + GPUI 代码，确保每个源文件严格 `<800` 行，同时 100% 保持 9 大智能体平台、9 家语音供应商、摘要一次重写、钥匙串信任、连续 PCM 播放与 5 大现代 GPUI 桌面窗口/面板的完整体验。
- 权威设计基准：`docs/ORIGINAL-UI-SPEC.md`、`docs/DESIGN-SPEC.md`、`crates/sonori-contract/src/lib.rs`
- 自动验收入口：`python3 scripts/check-rust-migration.py` 与 `scripts/check`
- 决策账本（`show-me-your-work`）：`.scratch/pstack-relay/decisions.tsv`
- 架构高水位账本：`.scratch/pstack-relay/ratchet.json`
- 下一棒提示词快照：`.scratch/pstack-relay/NEXT_PROMPT.md`

---

## 跨会话自治铁律（防过渡胶水、防单文件膨胀、防上下文截断）

1. **零历史兼容包袱（Zero Legacy Compatibility）**：
   - 不保留任何针对已退役平台、旧版 SQLite 导入、Swift v5 异构字典或无头 `AccessibilityNode` 模拟树的兼容层。调用方与被调方在同一切片内同步迁移并立即删除旧 API（`principle-migrate-callers-then-delete-legacy-apis`）。
2. **每文件硬上限 `<800` 行与最佳上下文包（Optimal Context Budget）**：
   - 每次新对话只读三样东西：① `.scratch/pstack-relay/NEXT_PROMPT.md`；② `docs/pstack-relay.md` 中本棒对应的 Outcome；③ 本棒 Context Pack 列出的目标文件。
   - 重构完成的每个 Crate 子模块严格控制在 `<800` 行以内（主流 `200–500` 行），确保后续任何对话的 Agent 都能一次完整读入单文件，彻底杜绝因 4,000–5,000 行巨型文件导致的上下文截断与幻觉。
3. **先减法后建设，每棒独立全绿收口（Subtract Before You Add & Verifiable Units）**：
   - 每一棒必须先删除该层死代码与过渡脚手架，再落盘纯净结构，并保证本棒结束时 `python3 scripts/check-rust-migration.py && scripts/check` 100% `PASS`。

---

## 全景切片队列（A → F）

### [x] Slice A: 门禁棘轮解绑、死脚本清理与单文件行数硬门禁就位
- **Playbook**: `Refactoring`
- **Outcome**: 【Context Pack: 只读 `scripts/check-rust-migration.py`、`scripts/check`、`scripts/build-app.sh`】升级 `scripts/check-rust-migration.py`（解除对 `LineupWallSnapshot`、`VoiceDrawerSnapshot`、`h_resizable` 等过渡符号的死锁以及禁止删除冗余测试的死棘轮，保留架构依赖边界与反 WebView/curl 静态扫描，并新增 per-crate 单文件 `<800` 行预算检查门禁）；清理仓库残存的旧 Swift/过渡脚本（删除 `scripts/generate-app-icon.swift`、`scripts/check-design.sh`、`scripts/build-development-app.sh`、`scripts/run-development.sh`、`scripts/inbox_snapshot.py` 及 `scripts/build-app.sh` 中第 32–37 行的旧 Swift SPM `.bundle` 复制循环）。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && scripts/pstack-relay selftest && scripts/check` 全部 `PASS`。
- **Evidence**: f734928;scripts/check-rust-migration.py;scripts/check;scripts/build-app.sh

### [x] Slice B: 契约与领域层破旧立新（`sonori-contract` + `sonori-domain` 纯净化与子模块拆分）
- **Playbook**: `Refactoring`
- **Outcome**: 【Context Pack: 只读 `crates/sonori-contract/src/lib.rs`、`crates/sonori-domain/src/lib.rs`、`Tests/golden/domain_invariants.json`、`Tests/golden/domain_state.json`】在 `sonori-domain` 中彻底删除 `LegacySqliteDump`、`load_or_migrate`、`is_retired_platform`（`yobiru`/`grok-bot-cache`/`kimi-cli`/`cursor`/`opencode`）、`normalize_source_id` 旧别名、`speakers_serde` 异构列表回退与 `unify_platform_voices` 一次性迁移标志；在 `sonori-contract` 中扩展富快照 `AppStoreSnapshot`（直接携带说话者、音色解析、平台连接与设置状态），将 `sonori-contract`（拆分为 `platforms.rs`、`providers.rs`、`intents.rs`、`lib.rs`）与 `sonori-domain`（拆分为 `settings.rs`、`speaker.rs`、`reducer.rs`、`lib.rs`）全部拆分为 `<500` 行的纯净子模块，并在 `scripts/check-rust-migration.py` 中对这两个 Crate 启用 `<800` 行硬门禁。
- **Done Predicate**: `cargo test -p sonori-contract -p sonori-domain && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，且 `crates/sonori-contract` 与 `crates/sonori-domain` 下无任何文件超过 600 行。
- **Evidence**: a60ebf1;crates/sonori-contract/src/lib.rs;crates/sonori-domain/src/lib.rs;scripts/check-rust-migration.py

### [x] Slice C: 摄取层与音频引擎破旧立新（`sonori-ingest` 4.3k 行与 `sonori-audio` 4.0k 行拆解瘦身）
- **Playbook**: `Refactoring`
- **Outcome**: 【Context Pack: 只读 `crates/sonori-ingest/src/lib.rs`、`crates/sonori-audio/src/lib.rs`】在 `sonori-ingest` 中彻底删除 `LegacyPlatformId`（`Gemini`/`Cursor`/`OpenCode` 退役钩子清理）、`OPENCODE_RETIRED_PLUGIN_DIGESTS` 与旧版 ZCode 钩子命令迁移分支，将 4,274 行单文件拆分为 `<550` 行的子模块（`types.rs`、`http.rs`、`webhooks/`、`dsh.rs`、`feeds.rs`、`installer.rs`）；在 `sonori-audio` 中将 4,029 行单文件拆分为 `<600` 行的子模块（`codec.rs`、`summary.rs`、`notices.rs`、`providers/{mod,edge,wire}.rs`、`queue.rs`、`session.rs`），统一 SHA-256/Base64/Hex 基础编解码原语，并在 `scripts/check-rust-migration.py` 中对 `sonori-ingest` 与 `sonori-audio` 启用 `<800` 行硬门禁。
- **Done Predicate**: `cargo test -p sonori-ingest -p sonori-audio && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，且 `crates/sonori-ingest` 与 `crates/sonori-audio` 下无任何文件超过 800 行。
- **Evidence**: 5ddbd8c;crates/sonori-ingest/src/lib.rs;crates/sonori-audio/src/lib.rs;scripts/check-rust-migration.py

### [x] Slice D: 原生宿主桥与主程序启动收敛（`sonori-macos-sys` 3.6k 行与 `sonori-app` 3.1k 行瘦身）
- **Playbook**: `Refactoring`
- **Outcome**: 【Context Pack: 只读 `crates/sonori-macos-sys/src/lib.rs`、`crates/sonori-app/src/lib.rs`、`Tests/golden/host_smoke_invariants.json`】将 `sonori-macos-sys` 的 3,606 行单文件按原生职责拆分为 `<650` 行的子模块（`appkit.rs`、`keychain.rs`、`speech.rs`、`language.rs`、`http.rs`、`capsule.rs`、`isolation.rs`），精简无头模拟桩；在 `sonori-app` 中将本机 `~/Library/Application Support/Sonori/state.json` 一次性迁移落盘为规范 Rust `DomainSettings` JSON 后，彻底删除 548 行 `SwiftV5StateBootstrap` 多态兼容解析器，并将 `sonori-app` 拆分为 `<700` 行的子模块（`bootstrap.rs`、`runtime.rs`、`session.rs`、`smoke.rs`、`cli.rs`），在 `scripts/check-rust-migration.py` 中对 `sonori-macos-sys` 与 `sonori-app` 启用 `<800` 行硬门禁。
- **Done Predicate**: `cargo test -p sonori-macos-sys -p sonori-app && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，且 `crates/sonori-macos-sys` 与 `crates/sonori-app` 下无任何文件超过 800 行。
- **Evidence**: 87b3a0b;crates/sonori-macos-sys/src/lib.rs;crates/sonori-app/src/lib.rs;scripts/check-rust-migration.py

### [ ] Slice E: 拔除 12,000 行无头 UI 阴影层与 `sonori-ui` 全模块 `<800` 行模块化
- **Playbook**: `Refactoring` + `Feature`
- **Outcome**: 【Context Pack: 只读 `crates/sonori-ui/src/lib.rs`、`crates/sonori-ui/src/menu_panel.rs`、`crates/sonori-ui/src/lineup_wall.rs`、`crates/sonori-ui/src/voice_drawer.rs`、`crates/sonori-ui/src/settings_view.rs`、`crates/sonori-ui/src/onboarding_view.rs`】彻底拔除 `crates/sonori-ui/src/lib.rs` 中 4,153 行的 Phase-1 无头 `AccessibilityNode` 虚拟树、`GpuiComponentBinding` 以及 `lineup_wall.rs`（387 行 `build_ax_tree`）和 `voice_drawer.rs`（600 行 `build_full_ax_tree`）中的合成 AX 树构建代码；将五大 GPUI 视图（`menu_panel`、`lineup_wall`、`voice_drawer`、`settings_view`、`onboarding_view`）与 `brand` 按状态/视图/组件拆分为全部 `<800` 行的清晰子模块，更新 `Tests/golden/ui_*.json` 为直接验证视图状态模型的测试，并在 `scripts/check-rust-migration.py` 中对全仓所有 7 个 Crate 强制启用 `<800` 行硬门禁。
- **Done Predicate**: `cargo test --workspace && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，且 `crates/` 下没有任何 `.rs` 文件超过 800 行。
- **Evidence**: pending

### [ ] Slice F: 全链路真窗验收、日常版重装与文档收口
- **Playbook**: `Verification` + `Shipping`
- **Outcome**: 【Context Pack: 只读 `scripts/app-lifecycle.py`、`docs/HANDOFF.md`、`docs/DECISIONS.md`】运行 `bash scripts/build-app.sh`、隔离真窗验收 `python3 scripts/app-lifecycle.py run --preview lineup` 与 `--preview onboarding`，使用 `SONORI_SIGN_IDENTITY=auto bash scripts/build-app.sh && python3 scripts/app-lifecycle.py install --app dist/Sonori.app --destination ~/Applications/Sonori.app --apply` 重装日常版 `~/Applications/Sonori.app`，投递 OpenAI 与 MiniMax 实时 `/hook` 播报验证 `201 Created`，并同步更新 `docs/HANDOFF.md` 与 `docs/DECISIONS.md`。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && bash scripts/build-app.sh && python3 scripts/app-lifecycle.py run --preview lineup && python3 scripts/app-lifecycle.py run --preview onboarding && scripts/check && scripts/pstack-relay status --require-all-done` 全部 `PASS`。
- **Evidence**: pending
