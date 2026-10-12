# S5.5：设计基础与 S1–S5 迁移

2026-10-13，分支 `codex/ui-s5.5-20261012`，实现提交 `35be86b`，[PR #41](https://github.com/semantic-craft/sonori/pull/41)。

## 范围与取值

- `Design/Theme.swift`：沿用 DESIGN-SPEC 的 GB 间距、圆角、反馈和动效；正文 `.body`，时间戳 `.subheadline`（macOS 11pt）。窗口尺寸保留原布局取值，集中为语义 token；24pt 大内边距沿用现有值，属于产品布局推断。
- `SonoriRow` / `SonoriRowStyle`：32pt 最小行高，6pt 连续圆角，悬停 8%、按下 14%、选中强调色 15%；禁用 40%。原生 Button 保留键盘与焦点行为，减弱动态效果时动画为 nil。
- `IconButton` 的点击区在 Button label 内补到 28×28；普通原生按钮通过 `RegularButtonStyle` 补足 label 最小点击区。`SectionHeader`、`EmptyState` 统一字号与留白。
- 迁移菜单栏、胶囊、设置、来源、服务连接 sheet、历史和引导。保留原生 NavigationSplitView、List、Form、LabeledContent、contextMenu。
- `AXID.swift` 集中迁移后的标识；设置窗口为 `sonori.settings.window`，窗口管理、冒烟与既有协调器测试共同引用。未改变 lineup 场景 ID 或 S6 的旧标识。
- `LineupWall.swift` / `LineupVoiceDrawer.swift` 完全未改，设计检查暂时排除。它们仍引用的 Pearl 实现暂留并使用 token；本切片中的 Pearl 用法已移除。无收件、播放管线或存储格式变化。

## 验证

- `bash scripts/check-design.sh`：通过（仅上述 S6 文件与 Design 目录排除）。
- `swift build`：通过。
- `swift test`：146 XCTest，8 项因显式真实服务/音频验收开关未开启而跳过，0 失败；46 Swift Testing，0 失败。跳过不算真实服务验收通过。
- `bash scripts/build-app.sh`：release 构建及 ad-hoc 签名验证通过；仅工作目录 `dist/Sonori.app`，未安装。
- 运行方式仅 `open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview`。来源根为隔离 fixture，语音凭据为内存替身。
- 初次 PID 80641 的 47 项中 46 通过、搜索焦点 1 失败；期间人工切换设置窗口可能干扰焦点。保留 [初次结果](smoke-interrupted.json)，独立 PID 83364 在无人工交互期间复验，47/47 通过，0 跳过，见 [最终结果](smoke.json)。

## 截图

组件由 `DesignPreviews` 的同一 fixture 视图在 NSHostingView 中渲染为 PNG，无来源或服务调用。浅色、深色、增强对比度（NSAppearance accessibilityHighContrastAqua）和大字号环境（dynamicTypeSize accessibility3）分别存档。macOS 字号对该环境的响应由系统决定；截图不能替代用户系统大字体/VoiceOver 验收。原生设置与来源截图来自本次隔离实例；文本可读、无切页镜像或截断。

| 浅色 | 深色 |
|---|---|
| ![浅色](components-light.png) | ![深色](components-dark.png) |

| 增强对比度 | 大字号环境 |
|---|---|
| ![增强对比度](components-contrast.png) | ![大字号环境](components-large.png) |

![声音与摘要](settings.png)

![来源](sources.png)

未进行真实来源、云服务、人耳听感或完整 VoiceOver 用户验收；仍留 #9。
