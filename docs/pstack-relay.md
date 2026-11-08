# PStack 接力队列（将 Sonori 从 Swift/SwiftUI/AppKit 完整迁移为 Rust + GPUI）

本文件是 PStack 跨对话自动接力的唯一全景队列（对应 Lauren Tan `pstack` 的 `figure-it-out`、`sequence-verifiable-units` 与 `Session pickup`）。
只维护每个对话切片（Slice）的**用户可感知效果（Outcome）**与**可证伪验收条件（Done Predicate）**，不在此写死内部代码实现细节。

- 总目标：将 Sonori 从 Swift/SwiftUI/AppKit 完整迁移为 Rust + GPUI（加极薄 macOS 原生宿主桥），保持全部 9 个智能体平台接入、内存收件箱与播报规则、钥匙串信任、无障碍与隔离验收（`app-lifecycle.py`）100% 行为等价
- 参考实现/材料：`docs/DECISIONS.md`、`crates/sonori-contract/src/lib.rs`、`tests/golden/*.json`
- 自动验收入口：`python3 scripts/check-rust-migration.py` 与 `scripts/check`
- 决策账本（`show-me-your-work`）：`.scratch/pstack-relay/decisions.tsv`
- 棘轮高水位账本：`.scratch/pstack-relay/ratchet.json`
- 下一棒提示词快照：`.scratch/pstack-relay/NEXT_PROMPT.md`

---

## 跨会话自治铁律（防上下文腐烂与防前后自相矛盾）

1. **编译期宪法优先（Zero Contradiction）**：
   - 全系统分为 4 层单向数据流：`sonori-ingest` -> `sonori-domain` -> `sonori-audio` / `sonori-macos-sys` -> `sonori-ui`（GPUI），所有跨层通信必须且只能使用 `crates/sonori-contract/src/lib.rs` 定义的类型与 Trait。
   - `python3 scripts/check-rust-migration.py` 会在每一棒结束时静态检查 `Cargo.toml` 依赖方向（例如严禁 `sonori-domain` 依赖 `tokio`/`gpui`/`reqwest`，严禁 `sonori-ui` 依赖 `sonori-ingest`），并检查测试与 Golden 向量数量的**单调递增棘轮（Ratchet）**，绝不允许后一棒破坏前一棒已通过的测试。
2. **三层上下文漏斗（Optimal Context Budget）**：
   - **必读交接包**：每次新会话启动只读 `.scratch/pstack-relay/NEXT_PROMPT.md`、`.scratch/pstack-relay/decisions.tsv` 最后 10 行、`crates/sonori-contract/src/lib.rs`。
   - **本棒工作舱**：只读写当前 Slice 负责的 1–2 个子 Crate 与对应的 `tests/golden/*.json`。
   - **旧 Swift 源码隔离**：主会话禁止直接通读 `Sources/*.swift`（16,744 行）。若确需核对某处历史边界行为，派发只读子代理（`research` 或 `poteto-agent`）读取单个 Swift 文件并仅向主会话返回 15 行以内的纯规则摘要与新增 Golden JSON 向量。
3. **动态滚动修正（Rolling Wave Re-planning）**：
   - 遇到技术选型分叉（如 GPUI 窗口绑定、音频流缓冲、无障碍暴露方式），当前 Agent 必须自己写最小原型或测试实测拍板（`never-block-on-the-human`），严禁把技术问题抛给主理人。
   - 若本棒实测推翻了后续未完成 Slice 的某项假设，当前 Agent 在运行 `scripts/pstack-relay advance` 之前，**必须直接更新本文件中后续 `[ ]` 切片的描述**，并在 `.scratch/pstack-relay/decisions.tsv` 记录转向理由。

---

## 全景切片队列（A → H）

### [x] Slice A: 现状摸底、编译期架构宪法、黄金测试杠杆与接力门禁就位
- **Playbook**: `Investigation` + `figure-it-out`
- **Outcome**: 盘点 Swift 现状（140 文件 / 16,744 行）与 Rust + GPUI 目标差距；建立 7 个子 Crate 的 Cargo Workspace 与 `crates/sonori-contract` 单向数据流宪法；落地首批 `tests/golden/domain_invariants.json` 与 `sonori-domain` 纯函数实现（平台启停与内存保留规则）；建立 `scripts/check-rust-migration.py` 架构防呆与棘轮门禁。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && scripts/pstack-relay selftest && scripts/check` 全部退出码为 0。
- **Evidence**: Cargo.toml;crates/sonori-contract/src/lib.rs;crates/sonori-domain/src/lib.rs;tests/golden/domain_invariants.json;scripts/check-rust-migration.py;docs/pstack-relay.md

### [x] Slice B: GPUI + macOS 原生宿主与隔离验收探针（攻克最高未知风险）
- **Playbook**: `Prototype` + `Feature`
- **Outcome**: 在 `crates/sonori-macos-sys` 与 `crates/sonori-ui` / `crates/sonori-app` 中跑通 macOS 菜单栏 `NSStatusItem`（关窗不退出、开窗显 Dock / 全关回菜单栏）、不抢焦点的顶部胶囊窗（`NSPanel`）、GPUI 内容窗口（阵容与设置骨架）以及 `--ui-smoke-test` / `--lineup-preview` 参数兼容，使其能输出合规的 `sonori-m1-smoke-<PID>.json` 并验证无障碍（AX）或测试内省通道。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && cargo test -p sonori-app -p sonori-macos-sys` 全部 `PASS`，且带 `--ui-smoke-test` 启动 `sonori-rust` 能生成全 `passed` 的 smoke JSON 报告。
- **Evidence**: 70c116f;crates/sonori-contract/src/lib.rs;crates/sonori-macos-sys/src/lib.rs;crates/sonori-ui/src/lib.rs;crates/sonori-app/src/lib.rs;Tests/golden/host_smoke_invariants.json

### [x] Slice C: 纯内存领域状态机完整闭环（`sonori-domain`）
- **Playbook**: `Feature`
- **Outcome**: 导出说话者继承、平台默认音色单一所有权（`#273`）、开场与完成去重、完成先到跳过未播开场、`state.json` 仅存设置不存正文、以及旧 SQLite 一次性迁移的 Golden 向量（`tests/golden/domain_state.json`），并在 `crates/sonori-domain` 中以 100% 纯函数实现。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && cargo test -p sonori-domain` 全部 `PASS`，且棘轮计数高于 Slice B。
- **Evidence**: 5194020;crates/sonori-contract/src/lib.rs;crates/sonori-domain/src/lib.rs;Tests/golden/domain_state.json

### [x] Slice D: 系统语言检查、钥匙串队列与摘要一次重写管道（`sonori-macos-sys` + `sonori-audio`）
- **Playbook**: `Feature`
- **Outcome**: 用 `objc2` / 原生绑定桥接 macOS `NLLanguageRecognizer`（含平假名去大写专名与版本号复判逻辑）和 `Security.framework` 钥匙串（工作队列限时读取、5 秒超时、测试进程默认内存替身）；在 `sonori-audio` 实现 LLM 摘要与日语简短摘要（80–120 字目标、160 字/三句上限、至多一次纯文本重写）及失败原因语音提示判定。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && cargo test -p sonori-macos-sys -p sonori-audio` 全部 `PASS`，覆盖专名日语放行、中文误返重写及测试宿主内存凭据断言。
- **Evidence**: d22c1f3;crates/sonori-contract/src/lib.rs;crates/sonori-macos-sys/src/lib.rs;crates/sonori-audio/src/lib.rs;Tests/golden/language_keychain_summary.json

### [x] Slice E: 多供应商 TTS 合成与连续 PCM 播放引擎（`sonori-audio`）
- **Playbook**: `Feature`
- **Outcome**: 在 `crates/sonori-audio` 实现 9 大语音供应商（OpenAI、Gemini、MiniMax、千问、Doubao、Grok、MiMo、DeepSeek、Edge TTS `Sec-MS-GEC`）及 macOS `AVSpeechSynthesizer` 系统声音合成器；建立基于连续 PCM 缓冲区的播放队列与 `GenerationId` 代数取消机制，消除分块合成段间停顿（`#188`）。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && cargo test -p sonori-audio` 全部 `PASS`，验证分块连续入队、代数取消抢占、备用声音串行回退与拒播提示句合成。
- **Evidence**: c916ffe;crates/sonori-contract/src/lib.rs;crates/sonori-macos-sys/src/lib.rs;crates/sonori-audio/src/lib.rs;Tests/golden/tts_playback_queue.json

### [x] Slice F: 9 大智能体平台摄取边界与 Hook 安装器（`sonori-ingest`）
- **Playbook**: `Feature`
- **Outcome**: 导出 9 大平台（Cindy、Claude Code、Codex、DeepSeek Harness V4 `zstd` 增量帧、Antigravity 精简/完整双轨 JSONL 回查、Grok Build、ZCode `turnId`/`stop_hook_active`、Grok Bot base32 缓存监听、Herdr Unix Socket 状态订阅）的 Golden 载荷测试集（`tests/golden/ingest_payloads.json`），并在 `crates/sonori-ingest` 实现全部解码器、Loopback `/hook` HTTP 接收端与隔离 Home Hook 安装卸载器。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && cargo test -p sonori-ingest` 全部 `PASS`，100% 跑通 9 大平台的正常、重复、取消/子代理过滤与坏数据容错 Golden 向量。
- **Evidence**: aa47307;crates/sonori-contract/src/lib.rs;crates/sonori-ingest/src/lib.rs;Tests/golden/ingest_payloads.json

### [x] Slice G: GPUI 阵容墙、四段折叠声音抽屉与菜单栏面板（`sonori-ui` 前半）
- **Playbook**: `Feature`
- **Outcome**: 在 Slice B 已建立的 `UiShellProjection`、`WindowChrome` 与无障碍/菜单内省骨架之上，于 `crates/sonori-ui` 中实现菜单栏面板（`PanelStatus` 同源推导标题/卡片/AX 值、`MenuEmptyState` 按 `PlatformLink` 分支）、阵容墙 `LineupWall`（`⌘L`）、以及四段手风琴折叠的声音侧栏 `LineupVoiceDrawer`（声音/播报/对话/高级、快捷预设即点即用无二次确认、等宽语速音量数值）及 `gpui-component` 视图绑定。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && cargo test -p sonori-ui` 全部 `PASS`，且隔离预览模式下阵容与声音抽屉状态投影检查全部通过。
- **Evidence**: ea9f42d;crates/sonori-contract/src/lib.rs;crates/sonori-ui/src/lib.rs;Tests/golden/ui_lineup_panel.json

### [x] Slice H: GPUI 设置窗口、首次引导、打包切流与收尾审计（`sonori-ui` 后半 + `sonori-app`）
- **Playbook**: `Feature` + `Shipping`
- **Outcome**: 完成 GPUI 设置窗口（`⌘,`：通用、声音与摘要、人设、平台详情置顶默认音色并直达同一 `LineupVoiceDrawer`）与首次引导 `Onboarding`；将 `sonori-macos-sys` 原生窗口事件循环与 `scripts/build-app.sh` 切换为打包 Rust + GPUI 产出的 `Sonori` 二进制，确保 `python3 scripts/app-lifecycle.py run --preview lineup` 与 `--preview onboarding` 原生全绿通过，执行对抗审查与最终审计。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && bash scripts/build-app.sh && python3 scripts/app-lifecycle.py run --preview lineup && scripts/check && scripts/pstack-relay status --require-all-done` 全部 `PASS`。
- **Evidence**: 419ae8c;crates/sonori-contract/src/lib.rs;crates/sonori-ui/src/lib.rs;crates/sonori-app/src/lib.rs;scripts/build-app.sh;Tests/golden/ui_settings_onboarding.json

---

## 现状 vs 目标差距对表与防冲突护栏

| 维度 | 当前 Swift 实现 (`Sources/`) | 目标 Rust + GPUI 实现 (`crates/`) | 防自相矛盾护栏 |
|---|---|---|---|
| **领域状态与内存边界** | `SonoriCore` (48 文件, 4,821 行)，`@MainActor InboxStore` + `LiveRetention` + `VoiceInheritance` | `sonori-contract` + `sonori-domain` 纯函数 Reducer，零异步/零 I/O 依赖 | `check-rust-migration.py` 禁止 `sonori-domain` 引入任何 I/O 或 UI crate；行为由 `tests/golden/*.json` 锁死 |
| **音频与摘要管道** | `SonoriAudio` (22 文件, 2,121 行)，`AVAudioPlayer` 分段播放存在 Edge 段间停顿 (`#188`) | `sonori-audio`，Tokio + 连续 PCM 播放队列 + `GenerationId` 代际取消 | 代际取消令牌 `GenerationId` 写入 `sonori-contract`，过期回调在类型层面被拦截 |
| **macOS 系统语义与钥匙串** | `NaturalLanguage` (`TextLanguageCheck`)、`Security` (`CredentialVault`)、`AVSpeechSynthesizer` | `sonori-macos-sys` 通过 `objc2` 直接调系统原生 API，不换第三方纯 Rust 语言识别库 | 保持与系统底层库 100% 同一实现，钥匙串 Service/Account 与固定证书签名 (`stable-sign-identity.sh`) 零改动 |
| **菜单栏宿主与 GPUI 视图** | `SonoriApp` (70 文件, 9,802 行)，SwiftUI `MenuBarExtra` + `NavigationSplitView` + `NSPanel` 胶囊 | `sonori-macos-sys` 管 `NSStatusItem` / `NSPanel` / Dock 显隐；`sonori-ui` (GPUI) 管阵容、抽屉与设置窗 | Slice B 优先验证 GPUI 宿主、无障碍与 `app-lifecycle.py` smoke 报告契约，视图只读 `ViewModelSnapshot`、只发 `UserIntent` |
