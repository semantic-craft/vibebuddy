# Sonori 架构与工程约束（全面对齐 `metasequoiaime/msime` 全原生路线，彻底弃用 GPUI）

本文规定 Sonori 破坏性重构后的分层方式与不可逾越的模块边界。历史兼容与 `gpui-kit` 实验层（`crates/sonori-ui`）整体清退下线，所有跨层状态同步、手绘组件与合成无障碍假树一律按本文标准清理。

## 核心演进原则（对标 `metasequoiaime/msime`）

1. **按「谁拥有什么状态」分层，共享的只有纯 Rust 内核，所有界面都用系统原生实现。**
   - 对齐 [`metasequoiaime/msime`](https://github.com/metasequoiaime/msime) 的内核与全原生宿主分离路线，彻底放弃 `gpui-kit` / `gpui-tray`（消除 22,387 行 `crates/sonori-ui` 手绘 UI 与数千行图形依赖锁文件）。
   - 全部业务规则、收件箱去重、音色继承、9 大智能体平台解码、Hook 安装、9 家语音供应商协议、摘要一次重写、连续 PCM 播放队列与钥匙串队列 100% 留在纯 Rust 内核中，只在 Rust 写一份。
   - macOS 桌面端（`platforms/macos/`）采用 **AppKit + SwiftUI** 原生宿主，通过版本化 C ABI（`crates/sonori-host-api`，`include/sonori_client.h`）静态链接 Rust 内核。
2. **AppKit 与 SwiftUI 职责明确，各司其职：**
   - **AppKit（macOS 桌面窗口与系统级宿主外壳）**：负责系统菜单栏常驻图标 `NSStatusItem`（五态神社铃铛 `SuzuGlyph`）、不抢焦点的顶部悬浮朗读胶囊 `NSPanel`（`.nonactivatingPanel` + `.canJoinAllSpaces`）、Dock 图标动态显隐策略（`NSApplication.ActivationPolicy`：打开阵容或设置窗时升为 `.regular`，全部关窗后恢复 `.accessory`）、窗口单例复用与红叉关闭隐藏（`NSWindowDelegate`）。
   - **SwiftUI（窗口内部声明式视图与原生无障碍）**：负责渲染 300pt 菜单栏面板（`MenuBarPanel`）、1180×740 三栏阵容墙（`LineupWall`）、380pt 四段折叠声音抽屉（`LineupVoiceDrawer`）、820×620 六栏设置窗口（`ShellSettingsView`）与 720×620 三步首次引导（`OnboardingView`），直接享有 macOS 原生字体排版、中文输入法候选框定位、系统焦点环与真实 VoiceOver 无障碍树。
3. **带代次（`revision: u64`）的不可变快照与单向意图（`UserIntent`）。**
   - SwiftUI 宿主不私藏业务状态副本，不写第二套音色继承或平台判断逻辑。
   - 宿主仅通过 `BackendRustClient` 读取来自 Rust 的带 `revision` 不可变快照（`WorkspaceSnapshot`），并在用户操作时向 Rust 发送类型化动作（`UserIntent` / `WorkspaceAction`）；异步操作由后台队列完成后比较 `revision` 单调递增更新界面。
4. **单文件硬上限（Rust `<800` 行，Swift `<500` 行）与零历史兼容包袱。**
   - 任何 Rust 源文件严格 `<800` 行（主流 `200–550` 行），任何 Swift 视图文件严格 `<500` 行，确保单次对话可完整读入单文件。
   - 不保留旧 SQLite 导入、已退役平台（`yobiru`/`grok-bot-cache`/`kimi-cli`/`cursor`/`opencode`）、Swift v5 异构字典解析器或无头虚拟 `AccessibilityNode` 阴影树。

## 分层与单向依赖图

```
macOS 原生宿主 (platforms/macos: AppKit 窗口/状态栏/胶囊外骨骼 + SwiftUI 声明式视图)
    ↓  版本化 C ABI (include/sonori_client.h, 静态链接 libsonori_host_api.a)
crates/sonori-app (及 sonori-host-api)  版本化 C 函数表 (sonori_rust_client_get)、异步常驻运行时、CLI 与隔离验收探针
    ↓
    ├── crates/sonori-domain       纯内存收件箱、说话者/音色继承与播报规则状态机（零 I/O、零网络、零 UI 依赖）
    ├── crates/sonori-ingest       9 大智能体平台解码器、本机 /hook HTTP 接收与隔离 Home Hook 安装器
    ├── crates/sonori-audio        9 家语音供应商协议、摘要一次重写管道与连续 PCM 播放队列
    ├── crates/sonori-macos-sys    Security.framework 钥匙串队列、NLLanguageRecognizer、AVSpeech 与 URLSession 桥
    └── crates/sonori-contract     跨模块代数类型、9 大平台与 9 家供应商契约、UserIntent 与 AppStoreSnapshot
```

## 破坏性清理清单（Clean-Slate Subtraction）

1. **彻底移除 GPUI 实验层（22,387 行）**：
   - 物理删除 `crates/sonori-ui/` 全目录（含 4,153 行无头 `AccessibilityNode` 虚拟树与 18,234 行手绘 GPUI 视图）。
   - 从 `Cargo.toml` 与 `crates/sonori-app/Cargo.toml` 移除 `gpui-kit` 与 `gpui-tray` 依赖。
   - 删除专用于测试 GPUI 虚拟树的 `Tests/golden/ui_lineup_panel.json` 与 `Tests/golden/ui_settings_onboarding.json`，保留核心领域、摄取、语音、语言钥匙串与宿主 smoke 的 6 份黄金测试集（195 条向量）。
2. **已完成的底层 Rust 内核净化（Slices B → D）**：
   - `sonori-contract`（4 文件，最大 423 行）与 `sonori-domain`（4 文件，最大 453 行）：已删除 `LegacySqliteDump`、退役平台与异构反序列化兼容层。
   - `sonori-ingest`（11 文件，最大 534 行）与 `sonori-audio`（12 文件，最大 524 行）：已删除 `LegacyPlatformId` 退役钩子清理并统一编解码原语。
   - `sonori-macos-sys`（9 文件，最大 535 行）与 `sonori-app`（7 文件，最大 668 行）：已将本机 `state.json` 迁移为规范 `DomainSettings` JSON 并删除 `SwiftV5StateBootstrap`。
