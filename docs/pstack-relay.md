# PStack 接力队列（基于 `gpui-kit` 1:1 还原 Sonori 原版桌面 UI 与原生常驻闭环）

本文件是 PStack 跨对话自动接力的唯一全景队列（对应 Lauren Tan `pstack` 的 `figure-it-out`、`sequence-verifiable-units` 与 `Session pickup`）。
只维护每个对话切片（Slice）的**用户可感知效果（Outcome）**、**最佳上下文包（Context Pack）**与**可证伪验收条件（Done Predicate）**。

- 总目标：拒绝任何 `WKWebView`/HTML/外部命令胶水代码，使用 `gpui-kit = "0.9.0"` 与 `gpui-tray = "0.3.0"`（加 `sonori-macos-sys` 原生窗口/钥匙串桥）按 `docs/ORIGINAL-UI-SPEC.md` 1:1 还原 Sonori 原版菜单栏神社铃铛、300pt 菜单栏面板、1180×740 三栏阵容墙、380pt 四段手风琴声音抽屉、820×620 六栏设置窗与 720×620 首次引导；在全部 UI 还原并通过视觉验收前，保持后台服务暂停。
- 权威设计基准：`docs/ORIGINAL-UI-SPEC.md`、`docs/DESIGN-SPEC.md`、`crates/sonori-contract/src/lib.rs`
- 自动验收入口：`python3 scripts/check-rust-migration.py` 与 `scripts/check`
- 决策账本（`show-me-your-work`）：`.scratch/pstack-relay/decisions.tsv`
- 棘轮高水位账本：`.scratch/pstack-relay/ratchet.json`
- 下一棒提示词快照：`.scratch/pstack-relay/NEXT_PROMPT.md`

---

## 跨会话自治铁律（防胶水代码、防上下文膨胀、防设计走样）

1. **零胶水代码硬门禁（Zero Glue Code）**：
   - `scripts/check-rust-migration.py` 静态扫描全部 `crates/**/*.rs`，严禁出现 `WKWebView`、`loadHTMLString`、`WebKit` 或 `/usr/bin/curl`。
   - 所有桌面视图必须使用 `gpui-kit`（`gpui` + `gpui-base` + `gpui-component`）的原生 GPU 渲染组件构建，状态由 `gpui::Entity<SonoriStore>` 驱动，严格复用 `sonori-domain` 纯函数 Reducer 与 `sonori-ui` 既有 `UiShellProjection` 投影模型。
2. **每棒最佳上下文包（Optimal Context Budget，<450 行）**：
   - 每次新对话只读三样东西：① `.scratch/pstack-relay/NEXT_PROMPT.md`；② `docs/ORIGINAL-UI-SPEC.md` 中与本棒对应的章节（<80 行）；③ 本棒负责的 1–2 个 Rust 模块文件。
   - `crates/sonori-ui/src/` 按职责拆分为独立子模块（`theme.rs`、`brand.rs`、`menu_panel.rs`、`lineup_wall.rs`、`voice_drawer.rs`、`settings_view.rs`、`onboarding_view.rs`），避免单文件膨胀导致上下文退化。
   - 若需核对原版 Swift 某处细微交互，只用 `git show 52c4997~1:Sources/SonoriApp/<FileName>.swift` 读取对应单文件，绝不通读历史目录。
3. **完成全部 UI 切片前不拉起常驻后台语音服务**：
   - Slice B → E 仅在隔离预览或单组件窗口下验证，不恢复 `~/Applications/Sonori.app` 后台常驻，直到 Slice F 全部 UI 验收通过后再一键启用。

---

## 全景切片队列（A → F）

### [x] Slice A: 结构清淤、剥离 WebView 胶水代码与固化原版 UI 规格基准
- **Playbook**: `Investigation` + `figure-it-out`
- **Outcome**: 停止无 UI 的后台 `Sonori` 进程并将 `state.json` 置为暂停；回滚并彻底清除 `sonori-macos-sys` 与 `sonori-app` 中的 `WKWebView`/HTML/`curl` 胶水代码；从 `52c4997~1:Sources/SonoriApp/` 恢复 `Resources/cindy-mark-*.png` 并提取 180 行精炼权威基准 `docs/ORIGINAL-UI-SPEC.md`；在 `scripts/check-rust-migration.py` 加上反胶水静态门禁，重排 Slice B → F 最佳上下文切片队列。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && scripts/pstack-relay selftest && scripts/check` 全部 `PASS`，且 `lsof -nP -iTCP:9876 -sTCP:LISTEN` 无监听进程。
- **Evidence**: docs/ORIGINAL-UI-SPEC.md;docs/pstack-relay.md;scripts/check-rust-migration.py;Resources/cindy-mark-28@2x.png

### [x] Slice B: 接入 `gpui-kit` 与 `gpui-tray`、暖色纸墨主题 `Theme`、`BrandTile` 与五态铃铛 `SuzuGlyph`
- **Playbook**: `Feature`
- **Outcome**: 【Context Pack: 只读 `docs/ORIGINAL-UI-SPEC.md` §1–§2、`Cargo.toml`、`crates/sonori-ui/src/lib.rs` 前 120 行】在 Workspace 引入 `gpui-kit = "0.9.0"` 与 `gpui-tray = "0.3.0"`；新建 `crates/sonori-ui/src/theme.rs`（实现 Dark `#1C1B19`/`#262421`、Light `#FAF8F5`/`#F3F0EA`、秋香色 `#C9A86A`/`#8C6D3F` 及原版间距/圆角/字号 Token）与 `crates/sonori-ui/src/brand.rs`（实现 9 大平台与 9 家语音服务商的 28pt/20pt `BrandTile` 24×24 SVG 渲染 + Cindy 位图加载，以及 18×18pt 五态神社铃铛 `SuzuGlyph` 渲染器）；在 `scripts/check-rust-migration.py` 锁定 `sonori-ui` 对 `gpui-kit` 的依赖检查。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && cargo test -p sonori-ui` 全部 `PASS`，且 `SuzuGlyph` 五态与 18 个 `BrandMark` 渲染测试通过。
- **Evidence**: a871dd3;Cargo.toml;crates/sonori-ui/Cargo.toml;crates/sonori-ui/src/theme.rs;crates/sonori-ui/src/brand.rs;scripts/check-rust-migration.py

### [x] Slice C: 原版 300pt 菜单栏面板 `MenuBarPanel`、托盘铃铛挂载与顶部悬浮胶囊 `CapsulePanel`
- **Playbook**: `Feature`
- **Outcome**: 【Context Pack: 只读 `docs/ORIGINAL-UI-SPEC.md` §3.1、`crates/sonori-ui/src/theme.rs`、`crates/sonori-ui/src/brand.rs`、按需查 `git show 52c4997~1:Sources/SonoriApp/MenuBarShell.swift`】新建 `crates/sonori-ui/src/menu_panel.rs`，使用 `gpui-kit` 组件 1:1 还原 300pt 宽的 `MenuBarPanel`（顶栏 `PhaseDot` + `朗读状态` + `待播 N 条`、`NowPlayingStack` 卡片与 `暂停`/`跳过`/`静音 15 分钟` 三键、`全局人设` 胶囊区、`最近播报` 3 行列表或 `EmptyState`、底部 `阵容 ⌘L` 与 `设置 ⌘,` 双键、`勿扰` 与 `退出` 菜单行）以及 520×48 不抢焦点的顶部 `CapsulePanel`；接通菜单栏点击弹出与收起。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && cargo test -p sonori-ui -p sonori-macos-sys` 全部 `PASS`，菜单栏面板状态投影与快捷键动作全覆盖。
- **Evidence**: 6024b06;crates/sonori-macos-sys/src/lib.rs;crates/sonori-ui/src/menu_panel.rs;crates/sonori-ui/src/lib.rs;scripts/check-rust-migration.py

### [x] Slice D: 原版三栏阵容墙窗口 `LineupWall`（1180×740：左栏平台导航 + 中栏说话者列表）
- **Playbook**: `Feature`
- **Outcome**: 【Context Pack: 只读 `docs/ORIGINAL-UI-SPEC.md` §3.2、`crates/sonori-ui/src/theme.rs`、`crates/sonori-ui/src/brand.rs`、按需查 `git show 52c4997~1:Sources/SonoriApp/LineupWall.swift`】新建 `crates/sonori-ui/src/lineup_wall.rs`，使用 `gpui_kit::component::resizable::h_resizable`、`Sidebar`、`List`、`TabBar`、`Tag::outline()` 与 `Switch` 1:1 还原 1180×740 的 `"阵容"` 窗口：左栏 280pt（`setupProgress` 进度卡、`"全部"`、9 大平台 28pt `BrandTile` 行与绿点状态、`"我的分组"`）；中栏（统一工具栏含 220pt `"搜索说话者或音色"` 与 `"新建分组…"`，`lifecycleBar` 含 `使用中`/`不活跃` 计数分段与队列状态，按平台分组的说话者行含 20pt `BrandTile`、继承音色芯片、规则图标、64pt 时间列、试听按钮与行尾独立静音 `Switch`）。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && cargo test -p sonori-ui` 全部 `PASS`，三栏布局、筛选、分组与行内静音切换测试通过。
- **Evidence**: d12af9e;crates/sonori-ui/src/lineup_wall.rs;crates/sonori-ui/src/lib.rs;scripts/check-rust-migration.py

### [x] Slice E: 原版右侧四段手风琴声音抽屉 `LineupVoiceDrawer`（380pt 检查器）
- **Playbook**: `Feature`
- **Outcome**: 【Context Pack: 只读 `docs/ORIGINAL-UI-SPEC.md` §3.3、`crates/sonori-ui/src/lineup_wall.rs`、按需查 `git show 52c4997~1:Sources/SonoriApp/LineupVoiceDrawer.swift`】新建 `crates/sonori-ui/src/voice_drawer.rs`，使用 `gpui-kit` 的 `TabBar`、`Collapsible`、`Input`、`Slider` 与 `Select` 1:1 还原 380pt 右侧检查器 `LineupVoiceDrawer`：头部（20pt `BrandTile`、名称 `Input`、`"完成"` 按钮、作用域文案、四段切换 `声音`/`播报`/`对话`/`高级`）；「声音」段的四行互斥折叠 `comboRow`（`音色` 含 `VoicePicker` 与搜索收藏、`人设`、`演绎` 含 `对比试听`、`内容`）加 `SourceBadge`、等宽数字 `语速`/`音量` 滑块、两列 `快捷预设（可选）` 填入卡、`试听与示例`；以及「播报」「对话」「高级」三段完整表单，嵌入 `LineupWall` 右栏。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && cargo test -p sonori-ui` 全部 `PASS`，四段切换、单行互斥手风琴展开、快捷预设与试听状态测试全部通过。
- **Evidence**: 4589817;crates/sonori-ui/src/voice_drawer.rs;crates/sonori-ui/src/lineup_wall.rs;crates/sonori-ui/src/lib.rs;scripts/check-rust-migration.py

### [x] Slice F: 原版六栏设置窗 `ShellSettingsView`、首次引导 `OnboardingView` 与异步常驻收口
- **Playbook**: `Feature` + `Shipping`
- **Outcome**: 【Context Pack: 只读 `docs/ORIGINAL-UI-SPEC.md` §3.4、`crates/sonori-ui/src/voice_drawer.rs`、`crates/sonori-app/src/lib.rs`】新建 `crates/sonori-ui/src/settings_view.rs`（820×620，左栏 170pt 固定六项：`通用`、`平台` 置顶默认音色直达 `LineupVoiceDrawer`、`声音与摘要` 9 家供应商钥匙串配置、`人设`、`播报`、`状态` 筛选胶囊与 24h 指标）与 `onboarding_view.rs`（720×620 三步首次引导）；在 `sonori-app` 接入非阻塞异步运行时（严禁主线程同步阻塞调用外部进程），打通 `python3 scripts/app-lifecycle.py run --preview lineup` 与 `--preview onboarding` 真窗渲染验收，最后重装 `~/Applications/Sonori.app` 并恢复 OpenAI + MiniMax 实时播报。
- **Done Predicate**: `python3 scripts/check-rust-migration.py && bash scripts/build-app.sh && python3 scripts/app-lifecycle.py run --preview lineup && python3 scripts/app-lifecycle.py run --preview onboarding && scripts/check && scripts/pstack-relay status --require-all-done` 全部 `PASS`。
- **Evidence**: 57626ca;crates/sonori-ui/src/settings_view.rs;crates/sonori-ui/src/onboarding_view.rs;crates/sonori-app/src/lib.rs;scripts/check-rust-migration.py
