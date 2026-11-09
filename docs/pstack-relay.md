# PStack 接力队列（对齐 MSIME 架构：纯 Rust 内核 + 版本化 C ABI + macOS 原生 AppKit/SwiftUI 宿主）

本文件是 PStack 跨对话自动接力的唯一全景队列（对应 Lauren Tan `pstack` 的 `figure-it-out`、`sequence-verifiable-units` 与 `Session pickup`）。
只维护每个对话切片（Slice）的**用户可感知效果（Outcome）**、**最佳上下文包（Context Pack）**与**可证伪验收条件（Done Predicate）**。

- 总目标：彻底抛弃对旧版异构 Schema、退役平台及 22,387 行 `gpui-kit` 实验 UI 层（`crates/sonori-ui`）的兼容包袱，按 [`metasequoiaime/msime`](https://github.com/metasequoiaime/msime) 范式将全仓重组为「**纯 Rust 内核（6 Crates，全文件 `<800` 行） + 版本化 C ABI（`sonori-host-api`） + macOS 原生 AppKit 外骨骼与 SwiftUI 主工作台（`platforms/macos/`）**」，100% 保持 9 大智能体平台、9 家语音供应商、摘要一次重写、钥匙串信任、连续 PCM 播放与原生 macOS 菜单栏/窗口体验。
- 权威设计基准：`docs/ARCHITECTURE.md`、`docs/ORIGINAL-UI-SPEC.md`、`docs/DESIGN-SPEC.md`、`crates/sonori-contract/src/lib.rs`
- 自动验收入口：`python3 scripts/check-rust-migration.py` 与 `scripts/check`
- 决策账本（`show-me-your-work`）：`.scratch/pstack-relay/decisions.tsv`
- 架构高水位账本：`.scratch/pstack-relay/ratchet.json`
- 下一棒提示词快照：`.scratch/pstack-relay/NEXT_PROMPT.md`

---

## 跨会话自治铁律（防过渡胶水、防单文件膨胀、防上下文截断）

1. **零历史兼容包袱与零 GPUI 残留（Zero Legacy Compatibility & Zero GPUI）**：
   - 不保留任何针对已退役平台、旧版 SQLite 导入、Swift v5 异构字典或 `gpui-kit` 模拟树的兼容层。调用方与被调方在同一切片内同步迁移并立即删除旧 API（`principle-migrate-callers-then-delete-legacy-apis`）。
2. **三层正交边界（Pure Rust Kernel / Versioned C ABI / Native AppKit+SwiftUI Host）**：
   - Rust 内核（`crates/`）零 UI 框架依赖；Swift 宿主（`platforms/macos/`）零业务逻辑与零直接网络请求，所有状态读写经 C ABI 快照与 `UserIntent` 完成（`principle-boundary-discipline`）。
3. **每文件硬上限 `<800` 行与最佳上下文包（Optimal Context Budget）**：
   - 每次新对话只读三样东西：① `.scratch/pstack-relay/NEXT_PROMPT.md`；② `docs/pstack-relay.md` 中本棒对应的 Outcome；③ 本棒 Context Pack 列出的目标文件。
   - 每个 Rust 源文件严格控制在 `<800` 行以内，确保后续任何对话的 Agent 都能一次完整读入单文件。

---

## 全景切片队列（A → H）

### [x] Slice A: 门禁棘轮解绑、死脚本清理与单文件行数硬门禁就位
- **Playbook**: `Refactoring`
- **Outcome**: 【Context Pack: 只读 `scripts/check-rust-migration.py`、`scripts/check`、`scripts/build-app.sh`】升级 `scripts/check-rust-migration.py`，新增 per-crate 单文件 `<800` 行预算检查门禁；清理仓库残存的旧过渡脚本（删除 `scripts/generate-app-icon.swift`、`scripts/check-design.sh`、`scripts/build-development-app.sh`、`scripts/run-development.sh`、`scripts/inbox_snapshot.py`）。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && scripts/pstack-relay selftest && scripts/check` 全部 `PASS`。
- **Evidence**: f734928;scripts/check-rust-migration.py;scripts/check;scripts/build-app.sh

### [x] Slice B: 契约与领域层破旧立新（`sonori-contract` + `sonori-domain` 纯净化与子模块拆分）
- **Playbook**: `Refactoring`
- **Outcome**: 【Context Pack: 只读 `crates/sonori-contract/src/lib.rs`、`crates/sonori-domain/src/lib.rs`、`Tests/golden/domain_invariants.json`、`Tests/golden/domain_state.json`】在 `sonori-domain` 中彻底删除 `LegacySqliteDump`、`load_or_migrate`、`is_retired_platform`、`normalize_source_id` 旧别名与 `speakers_serde` 异构列表回退；在 `sonori-contract` 中扩展富快照 `AppStoreSnapshot`，将 `sonori-contract` 与 `sonori-domain` 全部拆分为 `<500` 行的纯净子模块。
- **Done Predicate**: `cargo test -p sonori-contract -p sonori-domain && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，且 `crates/sonori-contract` 与 `crates/sonori-domain` 下无任何文件超过 600 行。
- **Evidence**: a60ebf1;crates/sonori-contract/src/lib.rs;crates/sonori-domain/src/lib.rs;scripts/check-rust-migration.py

### [x] Slice C: 摄取层与音频引擎破旧立新（`sonori-ingest` 4.3k 行与 `sonori-audio` 4.0k 行拆解瘦身）
- **Playbook**: `Refactoring`
- **Outcome**: 【Context Pack: 只读 `crates/sonori-ingest/src/lib.rs`、`crates/sonori-audio/src/lib.rs`】在 `sonori-ingest` 中彻底删除 `LegacyPlatformId`、`OPENCODE_RETIRED_PLUGIN_DIGESTS` 与旧版 ZCode 钩子命令迁移分支，拆分为 `<550` 行的子模块；在 `sonori-audio` 中拆分为 `<600` 行的子模块，统一 SHA-256/Base64/Hex 基础编解码原语。
- **Done Predicate**: `cargo test -p sonori-ingest -p sonori-audio && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，且 `crates/sonori-ingest` 与 `crates/sonori-audio` 下无任何文件超过 800 行。
- **Evidence**: 5ddbd8c;crates/sonori-ingest/src/lib.rs;crates/sonori-audio/src/lib.rs;scripts/check-rust-migration.py

### [x] Slice D: 原生宿主桥与主程序启动收敛（`sonori-macos-sys` 3.6k 行与 `sonori-app` 3.1k 行瘦身）
- **Playbook**: `Refactoring`
- **Outcome**: 【Context Pack: 只读 `crates/sonori-macos-sys/src/lib.rs`、`crates/sonori-app/src/lib.rs`、`Tests/golden/host_smoke_invariants.json`】将 `sonori-macos-sys` 按原生职责拆分为 `<650` 行的子模块；在 `sonori-app` 中将本机 `~/Library/Application Support/Sonori/state.json` 一次性迁移落盘为规范 Rust `DomainSettings` JSON 后，彻底删除 548 行 `SwiftV5StateBootstrap` 多态兼容解析器，并将 `sonori-app` 拆分为 `<700` 行的子模块。
- **Done Predicate**: `cargo test -p sonori-macos-sys -p sonori-app && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，且 `crates/sonori-macos-sys` 与 `crates/sonori-app` 下无任何文件超过 800 行。
- **Evidence**: 87b3a0b;crates/sonori-macos-sys/src/lib.rs;crates/sonori-app/src/lib.rs;scripts/check-rust-migration.py

### [x] Slice E: 拔除 2.2 万行 GPUI 实验层 `crates/sonori-ui`、确立 MSIME 式纯 Rust 内核 + AppKit/SwiftUI 架构底座
- **Playbook**: `Refactoring` + `Architecture`
- **Outcome**: 【Context Pack: 只读 `Cargo.toml`、`crates/sonori-app/src/lib.rs`、`scripts/check-rust-migration.py`、`docs/ARCHITECTURE.md`】彻底删除 22,387 行 `crates/sonori-ui/` 及 2 份 GPUI 黄金测试集（`Tests/golden/ui_lineup_panel.json`、`Tests/golden/ui_settings_onboarding.json`），从根 `Cargo.toml` 与 `crates/sonori-app` 中移除 `gpui-kit` 和 `gpui-tray` 依赖；编写 `docs/ARCHITECTURE.md` 确立 MSIME 式「纯 Rust 内核 + 版本化 C ABI + macOS 原生 AppKit/SwiftUI 宿主」三层边界，并在 `scripts/check-rust-migration.py` 中对全仓所有 Crate 强制启用 `<800` 行硬门禁与反 GPUI 依赖门禁。
- **Done Predicate**: `cargo test --workspace && python3 scripts/check-rust-migration.py && scripts/pstack-relay selftest && scripts/check` 全部 `PASS`，全仓 `files_over_800=0` 且零 GPUI 依赖。
- **Evidence**: 44a11b2;docs/ARCHITECTURE.md;Cargo.toml;scripts/check-rust-migration.py

### [x] Slice F: 新建 `crates/sonori-host-api` 版本化 C ABI（`include/sonori_client.h`）与带代次（`revision`）工作台快照投影
- **Playbook**: `Architect` + `Feature`
- **Outcome**: 【Context Pack: 只读 `docs/ARCHITECTURE.md`、`crates/sonori-contract/src/lib.rs`、`crates/sonori-app/src/session.rs`、`crates/sonori-app/src/smoke.rs`】参照 `metasequoiaime/msime` 与 `kotone-host-api` 模式新建 `crates/sonori-host-api`（产出 `rlib` + `staticlib` `libsonori_host_api.a` 与头文件 `crates/sonori-host-api/include/sonori_client.h`），导出版本协商（`sonori_host_api_version`）、不透明句柄生命周期（`sonori_runtime_create_with_cli_json` / `sonori_runtime_destroy`）、单调代次轮询（`sonori_runtime_poll_revision`）、全量工作台快照投影（`sonori_runtime_snapshot_json`，一次给出菜单栏五态铃铛、正在播报、最近 3 条回报、阵容墙说话者卡片、四段折叠抽屉状态、设置窗六栏状态与首次引导三步状态）、用户意图派发（`sonori_runtime_dispatch_intent_json`）与密钥保险箱操作（`sonori_runtime_credential_action_json`），并附带 C ABI 往返与代次推进集成测试。
- **Done Predicate**: `cargo test --workspace && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`，`crates/sonori-host-api/include/sonori_client.h` 存在且 `crates/` 下所有 `.rs` 文件 `<800` 行。
- **Evidence**: 61acbc8;crates/sonori-host-api/include/sonori_client.h;crates/sonori-host-api/src/lib.rs;scripts/check-rust-migration.py

### [x] Slice G: 建立 `platforms/macos` 原生 AppKit 外骨骼（`NSStatusItem` 五态铃铛、`MenuBarPanel`、`CapsulePanel` 与 Dock 显隐策略）
- **Playbook**: `Feature`
- **Outcome**: 【Context Pack: 只读 `docs/ARCHITECTURE.md`、`docs/ORIGINAL-UI-SPEC.md`、`crates/sonori-host-api/include/sonori_client.h`；可参考 Git 历史 `git show 404b57d:Sources/SonoriApp/MenuBarShell.swift`、`StatusPanel.swift`、`SuzuGlyph.swift`、`Theme.swift`】新建 `platforms/macos/Package.swift` 与 `platforms/macos/Sources/SonoriMacOS/`，建立链接 `libsonori_host_api.a` 的 Swift C 桥接层 `SonoriBridge.swift`（按 50ms 轻量轮询 `sonori_runtime_poll_revision` 并在代次变化时拉取 `WorkbenchSnapshot`）；用原生 **AppKit** 实现 `AppDelegate.swift`（管理 `NSApp.setActivationPolicy(.accessory / .regular)`、主菜单全局快捷键 `⌘L` / `⌘,` / `⌘F` / `⇧⌘Space` / `⇧⌘→` / `⇧⌘D`）、`NSStatusItem` 五态矢量铃铛 `SuzuGlyph.swift`、300pt 菜单栏弹出面板 `MenuBarPanel.swift` 及 520×48 顶部不抢焦点胶囊 `CapsulePanel.swift`（`NSPanel` `.nonactivatingPanel` + `canBecomeKey == false`）。
- **Done Predicate**: `cargo build --release -p sonori-host-api && swift test --package-path platforms/macos && python3 scripts/check-rust-migration.py && scripts/check` 全部 `PASS`。
- **Evidence**: cd84beb;platforms/macos/Package.swift;platforms/macos/Sources/SonoriMacOS/SonoriBridge.swift;platforms/macos/Sources/SonoriMacOS/AppDelegate.swift;scripts/check-rust-migration.py

### [x] Slice H: 建立 `platforms/macos` 原生 SwiftUI 主工作台（阵容墙、四段声音抽屉、六栏设置窗与三步引导）及全链路打包验收
- **Playbook**: `Feature` + `Verification`
- **Outcome**: 【Context Pack: 只读 `docs/ORIGINAL-UI-SPEC.md`、`docs/DESIGN-SPEC.md`、`platforms/macos/Package.swift`、`scripts/build-app.sh`、`scripts/app-lifecycle.py`；可参考 Git 历史 `git show 404b57d:Sources/SonoriApp/LineupWall.swift`、`LineupVoiceDrawer.swift`、`SourceSettingsView.swift`、`VoiceProviderSettingsView.swift`、`PersonaSettingsView.swift`、`AnnounceSettingsView.swift`、`OnboardingView.swift`】在 `platforms/macos/Sources/SonoriMacOS/` 中用原生 **SwiftUI**（经 `NSHostingController` 挂载到 AppKit 独立 `NSWindow`）实现 1180×740 阵容墙 `LineupWallView.swift`、380pt 四段折叠声音抽屉 `LineupVoiceDrawerView.swift`、820×620 六栏设置窗 `ShellSettingsView.swift` 与 720×620 三步首次引导 `OnboardingView.swift`；更新 `scripts/build-app.sh` 编译 `libsonori_host_api.a` + `platforms/macos` 原生可执行文件打包 `dist/Sonori.app`，跑通 `python3 scripts/app-lifecycle.py run --preview lineup` 与 `--preview onboarding` 真窗验收，重装日常版 `~/Applications/Sonori.app` 并更新 `docs/HANDOFF.md`。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && bash scripts/build-app.sh && python3 scripts/app-lifecycle.py run --preview lineup && python3 scripts/app-lifecycle.py run --preview onboarding && scripts/check && scripts/pstack-relay status --require-all-done` 全部 `PASS`。
- **Evidence**: a09d238;platforms/macos/Package.swift;platforms/macos/Sources/SonoriMacOS/LineupWallView.swift;platforms/macos/Sources/SonoriMacOS/LineupVoiceDrawerView.swift;platforms/macos/Sources/SonoriMacOS/ShellSettingsView.swift;platforms/macos/Sources/SonoriMacOS/OnboardingView.swift;scripts/build-app.sh
