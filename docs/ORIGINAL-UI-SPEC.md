# Sonori 原版界面规格与 GPUI Kit 还原基准

本文件提取自原版 `Sources/SonoriApp/`（提交 `52c4997~1`）与 `docs/DESIGN-SPEC.md`，作为 `crates/sonori-ui` 与 `crates/sonori-app` 在 `gpui-kit = "0.9.0"` 下还原界面的唯一视觉与结构基准。严禁使用 `WKWebView`、内嵌 HTML 或外部命令行胶水代码。

---

## 1. 色彩、间距、字号与窗口尺寸（原 `Design/Theme.swift`）

### 1.1 表面语义色（Calm Native 暖色纸墨体系）
- **画布背景（`Surface.canvas`）**：
  - DarkAqua：`sRGB(0.110, 0.106, 0.098)` -> `#1C1B19`
  - Aqua：`sRGB(0.980, 0.973, 0.960)` -> `#FAF8F5`
- **卡片表面（`Surface.card`）**：
  - DarkAqua：`sRGB(0.150, 0.141, 0.130)` -> `#262421`
  - Aqua：`sRGB(0.953, 0.941, 0.918)` -> `#F3F0EA`
- **温和提示色（`Surface.caution`，传统中国色「秋香／缃色」）**：
  - DarkAqua：`sRGB(0.788, 0.659, 0.416)` -> `#C9A86A`
  - Aqua：`sRGB(0.549, 0.427, 0.247)` -> `#8C6D3F`
- **透明度（`Theme.Opacity`）**：
  - `hover = 0.08`、`pressed = 0.14`、`selected = 0.15`、`disabled = 0.40`、`mutedRow = 0.60`、`border = 0.12`

### 1.2 间距与圆角（`Theme.Space` & `Theme.Radius`）
- **Space**：`xxs = 2`、`xs = 4`、`sm = 8`、`md = 12`、`lg = 16`、`xl = 20`、`xxl = 24`
- **Radius**：`sm = 4`、`base = 6`、`lg = 8`、`xl = 12`、`tileRatio = 0.25`（方块图标圆角为边长的 1/4）

### 1.3 窗口与分栏几何尺寸（`Theme.Size`）
- **菜单栏图标与面板（`MenuBarShell.swift`）**：
  - 铃铛图标 `menuGlyph = 18×18pt`，间距 `menuStatusGap = 3pt`，待播计数 `menuCount = 12pt semibold monospaced`
  - 弹出面板宽度 `menuWidth = 300pt`，内边距 `12pt`
- **阵容窗口（`LineupWall.swift`，标题 `"阵容"`，快捷键 `⌘L`）**：
  - 默认窗口尺寸：`1180 × 740`
  - 左栏平台侧栏：`min = 260`、`ideal = 280`、`max = 300`，行高 `sidebarRow = 52pt`
  - 中栏说话者列表：`min = 360`，顶部状态分段宽 `lineupFilterWidth = 200`，搜索框宽 `toolbarSearchWidth = 220`，右侧时间列宽 `lineupTimeColumn = 64`
  - 右栏声音抽屉（`LineupVoiceDrawer.swift`）：`min = 320`、`ideal = 380`、`max = 440`
- **设置窗口（`ShellSettingsView`，快捷键 `⌘,`）**：
  - 窗口尺寸：`820 × 620`，左侧栏宽 `sidebar = 170pt`
- **首次引导窗口（`OnboardingView.swift`，标题 `"开始使用 Sonori"`）**：
  - 窗口尺寸：`720 × 620`，来源标签列宽 `110pt`
- **顶部悬浮胶囊（`CapsulePanel`，不抢焦点 `NSPanel`）**：
  - 尺寸：`520 × 48`，距屏幕顶部 `80pt`

---

## 2. 神社铃铛图标与平台/服务商品牌方块（原 `SuzuGlyph.swift` & `BrandMark.swift`）

### 2.1 菜单栏神社铃铛（`SuzuGlyph`，18×18pt y-down 坐标系，模板渲染）
- **挂绳三颗珠子**：圆心 `(9, 1.1)`、`(9, 2.9)`、`(9, 4.7)`，半径 `0.85` 实心圆
- **铃身**：圆心 `(9, 11.3)`，半径 `5.2`，线宽 `1.3`
- **铃口横缝**：线段 `(7, 14) -> (11, 14)`，线宽 `1.3`（圆头）
- **五态变化**：
  1. `quiet`（安静）：三珠 + 空心铃身 + 横缝
  2. `speaking`（正在朗读）：绕 `(9, 1.1)` 逆时针旋转 `8°`，左侧两道声波弧线（`chordX = 2.9, halfChord = 1.8, r = 2.6` 与 `chordX = 1.3, halfChord = 3.0, r = 4.6`）
  3. `pending`（等待播放）：`quiet` + 右上角实心圆点 `(15.3, 3.0, r = 2.1)`
  4. `paused`（已暂停）：三珠 + 无横缝铃身 + 铃内双竖线 `(7.7, 11.4)->(7.7, 14.8)` 与 `(10.3, 11.4)->(10.3, 14.8)`
  5. `doNotDisturb`（勿扰）：三珠 + 实心铃身（擦除横缝） + 右上角新月 `(15, 3.2, r = 2.6)` 擦除 `(16.4, 2.2, r = 2.1)`

### 2.2 平台与语音服务商 `BrandTile`（28pt 侧栏 / 20pt 行内）
- **9 大平台色值与图标**：
  - `cindy`：`#F70121`，位图 `Resources/cindy-mark-{20,28}{,@2x}.png`
  - `claude-code`：`#6E5544`，符号 `asterisk`
  - `deepseek-harness`：`#3B5384`，24×24 SVG `Paths.deepseek`
  - `codex`：`#23211E`，24×24 SVG `Paths.openai`
  - `grok-build`：`#23211E`，24×24 SVG `Paths.grok`
  - `zcode`：`#33302C`，24×24 SVG `Paths.zcode`
  - `antigravity`：`#3B5B7C`，符号 `sparkles`
  - `grok-bot`：`#397B84`，24×24 SVG `Paths.grokBot`
  - `herdr`：`#2E7D6B`，符号 `rectangle.split.3x1`
- **9 家语音服务商色值与图标**：
  - `openai`：`#1E7A65`（`Paths.openai`）
  - `minimax`：`#A83E53`（`Paths.minimax`）
  - `gemini`：`#6E5B8A`（`Paths.gemini`）
  - `grok`：`#23211E`（`Paths.grok`）
  - `qwen`：`#524DA3`（`Paths.qwen`）
  - `doubao`：`#3D6E85`（`Paths.bytedance`）
  - `deepseek`：`#3B5384`（`Paths.deepseek`）
  - `edgeTTS`：`#2E7D6B`（`Paths.edge`）
  - `system`：`#6E6A63`（`Paths.apple`）

---

## 3. 四大核心视图结构与 `gpui-kit` 组件契约

### 3.1 菜单栏面板（`MenuBarPanel`，300pt 宽）
1. **顶栏状态行**：`PhaseDot` + `status.headline`（semibold，AX `sonori.panel.phase`） + 右侧 `"待播 N 条"` / `"没有待播"`（AX `sonori.menu.pending`）。
2. **正在朗读卡片（`NowPlayingStack`）**：`Surface.card` 圆角 `8pt` 描边卡片；显示当前朗读说话者、`人设 · 音色`、正文（最多 3 行）或空闲状态文案；底部三等分按钮：`暂停`/`继续`（`sonori.panel.pause`）、`跳过`（`sonori.panel.skip`）、`静音 15 分钟`/倒计时（`sonori.panel.mute`）。
3. **全局人设区**：标题 `"全局人设"` + 右侧 `"管理…"` 链接按钮 + `PersonaChips`（首项 `"标准"`，其余来自 `PersonaLibrary`）。
4. **最近播报区 / 空状态**：无回报时渲染 `EmptyState`；有回报时标题 `"最近播报"` + 最多 3 条 `SonoriRow`（20pt `BrandTile` + 说话者名 + 标题 + 相对时间，点击重播，支持右键菜单：`复制原文`、`在阵容里调整…`、`平台默认…`）。
5. **底部操作区**：双列等宽按钮 `阵容 ⌘L`（`sonori.menu.lineup`）与 `设置 ⌘,`（`sonori.menu.settings`），下方菜单行 `勿扰`（`⇧⌘D`，带勾号）与 `退出`（`⌘Q`）。

### 3.2 阵容墙窗口（`LineupWall`，1180×740）
- 使用 `gpui_kit::component::resizable::h_resizable` 构建三栏：
  1. **左栏（280pt）**：顶部 `setupProgress` 接入进度卡（若未全接入） + `"全部"` 行 + 各平台行（28pt `BrandTile` + 平台名 + 说话者数量 + 绿点状态文案 + 右侧 `ⓘ` 打开该平台设置） + `"我的分组"`。
  2. **中栏（自适应）**：
     - 窗口工具栏：标题 `"阵容"`，副标题 `"N 个声音配置 · M 个项目已静音"`，右侧搜索框 `"搜索说话者或音色"`（220pt）与 `"新建分组…"` 按钮。
     - 生命周期栏（`lifecycleBar`）：左侧分段控件 `使用中 (N)` / `不活跃 (M)`，右侧播放状态与 `"队列 N"` 状态点。
     - 说话者列表：按平台分组，每行包含 20pt `BrandTile`、`"项目 · "` 或 `"平台 · "` 名称 + 最近回报副标题、`InheritanceCopy.voiceChip` 圆角描边标签、状态标签、钉住图标、规则图标（`text.bubble` / `star` / `bell`）、64pt 右对齐时间列、行内试听按钮、以及行尾独立的静音 `Switch`。
  3. **右栏检查器（`LineupVoiceDrawer`，选中说话者时展开，380pt）**：见 3.3。

### 3.3 四段声音抽屉（`LineupVoiceDrawer`，380pt）
- **头部**：20pt `BrandTile` + 名称输入框 `Input` + `"完成"` 按钮 + 作用域说明文案 + 四段分段器（`声音` | `播报` | `对话` | `高级`）。
- **「声音」分段**：
  1. **当前组合（手风琴互斥折叠 `comboRow`，同一时间仅展开一项，右侧带 `SourceBadge`）**：
     - `音色`：折叠显示 `"OpenAI  Marin"`；展开显示当前音色说明、`恢复默认`、搜索框 `"搜索服务商或音色（如 OpenAI、Alloy）"` 与 `VoicePicker` 音色列表（支持收藏星标、试听、点击切换）。
     - `人设`：折叠显示 `"跟随全局（标准）"`；展开显示 `PersonaChips`。
     - `演绎`：折叠显示 `"跟随人设"`；展开显示 `DeliveryCatalog` 胶囊 + `"自定义指令"` 输入框 + `"对比试听"` 行。
     - `内容`：折叠显示 `"读原文"` 或摘要风格；展开显示 `ContentStyle` 胶囊。
  2. **语速与音量滑块**：`语速`（`0.5×–1.5×` 等宽数字 + `Slider`）与 `音量`（`0%–100%` 等宽数字 + `Slider`）。
  3. **快捷预设（可选）**：2 列网格卡片，右上角 `"填入"` 胶囊按钮，点击直接应用无确认弹窗。
  4. **试听与示例**：显示 `ComboSample` 渲染出的示例文本与字数 + `"试听当前组合"` 按钮 + 底层合成指令说明。

### 3.4 六栏设置窗口（`ShellSettingsView`，820×620）与首次引导（`OnboardingView`，720×620）
- **设置窗口左栏（170pt）固定 6 项**：
  1. `通用`（`gearshape`）：朗读开关、顶部胶囊开关、登录启动开关、高级（隐藏菜单栏图标）。
  2. `平台`（`tray.and.arrow.down`）：9 大平台列表与详情页（顶部置顶平台默认声音卡片，点击直达共享 `LineupVoiceDrawer`；下方为 Hook 一键配置开关）。
  3. `声音与摘要`（`waveform`）：9 家语音服务商状态与钥匙串密钥配置弹窗 + 摘要文本服务编辑器。
  4. `人设`（`theatermasks`）：全局默认人设与自定义人设增删改。
  5. `播报`（`megaphone`）：前缀语规则、新会话自我介绍、定时勿扰时段。
  6. `状态`（`waveform.path.ecg`）：顶部筛选胶囊（`全部` / `不一致` / `超限` / `未知`）、平台证据表与 24 小时内存健康指标。
