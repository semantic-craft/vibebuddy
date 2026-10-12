# Sonori 设计规范 v1（融合 Cursor + Grok Bot，对齐 Apple HIG）

## 来源
- **[GB]** Grok Bot 桌面版的打包 CSS。在 Helios 上对 `/Applications/Grok Bot.app/Contents/Resources/app.asar` 只读执行 `grep`，2026-10-12。这是真实的产品 UI token。
- **[CE]** Cursor 编辑器 `workbench.desktop.main.css`，在 Helios 上只读 `grep`。
- **[CW]** cursor.com 官网 CSS，见 cursor-design-language.md。
- 「推断」表示是我们的取值，不是来源原文。

关键实测值：
- **字号 [GB]：** xs 11 / sm 12 / **base 13** / lg 14 px。
- **行高 [GB]：** 14 / 16 / **18** / 22 px。
- **控件高度 [GB]：** xs 20 / sm 24 / **base 28** / lg 32 px。侧栏菜单行、托盘行的最小高度 = 28px；下拉选项行的最小高度 = 30px。
- **间距 [GB]：** 4px 基础单位，加 1/2/3/5/6/7/9/10/11/13/14 等半档。
- **圆角 [GB]：** xs 2 / sm 4 / base 6（另一套主题里是 8）/ lg 8（10）/ xl 12（14）/ 2xl 14（16）/ full。
- **图标 [GB]：** 侧栏前置图标 14px，操作图标 13px。
- **动效 [GB]：** instant 50ms / fast 100ms / normal 150ms / slow 200ms / slower 300ms。
- **颜色 [GB]：**
  - 层级都用基色混透明度：次要文字 74%（某个主题里 60%），三级文字 60%。
  - 背景 8% / 14% / 20%。
  - 描边 8% / 12% / 20%。
  - 强调色是蓝色（#599CE7；sand 主题 #1680f3，悬停 #126fd4）。
- **Cursor 编辑器按钮 [CE]：** `.monaco-button` 高 24px，水平内边距 12px。
- **官网 [CW]：** 产品 UI 字号 11 / 12 / 13 px，圆角 8，动效 140–250ms。

结论：真实产品的正文是 13px、标准控件 28px，正好等于我们草案的下限，所以**下限保持 13pt / 28pt**。列表行取 32pt（= GB 的 lg），比 GB 的 28 略宽松，作为菜单栏弹窗的舒适档（推断）。

## UX：尺寸、密度、反馈、状态
- **字号：** 正文 13pt（`.body`，行高约 18）。标题 13pt 半粗（`.headline`）。分区标题 15pt（`.title3`）。次要文字仍是 13pt，只是颜色变浅。11pt（`.subheadline`）只用于时间戳和角标，不承载可操作的信息。**禁止 12pt 以下的正文。**
- **密度：**
  - 行高 ≥32pt，紧凑列表 ≥28pt。
  - 行内水平内边距 8，图标和文字之间 8。
  - 分组间距 12，弹窗外边距 12–16。
- **控件：** 统一 `.controlSize(.regular)`（macOS 约 22pt 高）。外层用 `frame(minHeight: 28)` 把点击区补足到 28；图标按钮做成 28×28 的方形点击区。
- **圆角：**
  - 小控件 / 徽标：4。
  - 行、输入框：6（GB 的 base）。
  - 卡片：8。
  - 弹窗内分组：12。
  - 胶囊：`Capsule()`。
  - 全部用 `.continuous` 样式。
- **反馈：**
  - 悬停：填充 8%（`.quaternary`），描边加深一级。
  - 按下：14%。
  - 选中：强调色 15% 填充 + 强调色文字。
  - 焦点：系统焦点环，不自己画。
- **状态：** 每个列表 / 区块都要设计 正常 / 悬停 / 选中 / 禁用（不透明度 0.4，推断）/ 加载（`ProgressView().controlSize(.regular)` 只作指示器，不可点）/ 空 / 错误 七种状态。空状态和错误状态都要有一句说明加一个可执行按钮。
- **动效：** 悬停 0.10s、常规 0.15s、展开 0.20s、面板 0.30s，曲线 easeInOut。开启「减少动态效果」时一律不做动画。
- **颜色：** 只用系统语义色和 `Color.accentColor`，不引入 Cursor 橙或 GB 蓝。原因：要尊重用户在系统里选的强调色（HIG）。

## DX：唯一的 Tokens 文件
放在 `Sonori/Design/Theme.swift`。业务视图里禁止出现数字字面量和 `Color(red:)`；在 CI 里用 `rg` 拦截。

```swift
import SwiftUI

enum Theme {
    enum Font {                       // [GB] 11/12/13/14
        static let body     = SwiftUI.Font.body                 // 13pt
        static let emphasis = SwiftUI.Font.body.weight(.medium)
        static let headline = SwiftUI.Font.headline             // 13pt semibold
        static let section  = SwiftUI.Font.title3               // 15pt
        static let meta     = SwiftUI.Font.subheadline          // macOS 11pt，仅限时间戳/角标
        static let mono     = SwiftUI.Font.body.monospaced()
    }
    enum Space {                      // 4pt 栅格 [GB][CW]
        static let xxs: CGFloat = 2, xs: CGFloat = 4, sm: CGFloat = 8
        static let md: CGFloat = 12, lg: CGFloat = 16, xl: CGFloat = 20
    }
    enum Radius {                     // [GB] 4/6/8/12
        static let sm: CGFloat = 4, base: CGFloat = 6, lg: CGFloat = 8, xl: CGFloat = 12
    }
    enum Size {                       // [GB] height-base 28 / lg 32
        static let hitMin: CGFloat = 28
        static let row: CGFloat = 32
        static let rowCompact: CGFloat = 28
        static let icon: CGFloat = 16      // SF Symbol 点数（推断，比 GB 14px 略大，照顾易读性）
        static let avatar: CGFloat = 24
    }
    enum Opacity {                    // [GB] 8/14/20、disabled
        static let hover = 0.08, pressed = 0.14, selected = 0.15 /* 推断 */, disabled = 0.4 /* 推断 */
    }
    enum Motion {                     // [GB] 100/150/200/300ms
        static let fast = Animation.easeInOut(duration: 0.10)
        static let normal = Animation.easeInOut(duration: 0.15)
        static let slow = Animation.easeInOut(duration: 0.20)
        static let panel = Animation.easeInOut(duration: 0.30)
        static func or(_ a: Animation, reduce: Bool) -> Animation? { reduce ? nil : a }
    }
}

struct HitArea: ViewModifier {        // 点击区统一入口
    func body(content: Content) -> some View {
        content.frame(minWidth: Theme.Size.hitMin, minHeight: Theme.Size.hitMin)
               .contentShape(Rectangle())
    }
}
extension View { func hitArea() -> some View { modifier(HitArea()) } }
```

**规则**
1. 新增 token 只能改 Theme.swift。PR 里写清楚来源（GB / CE / CW / HIG / 推断）。
2. 通用组件放在 `Design/Components/`：`SonoriRow`、`IconButton`、`SectionHeader`、`EmptyState`。业务视图只组合这些组件。
3. 用 SwiftUI Preview 覆盖浅色 / 深色 / 增强对比度 / 大字号四种组合。
4. CI 检查：`rg -n '\.font\(\.system\(size:|cornerRadius: *[0-9]|padding\([0-9]|controlSize\(\.(small|mini)\)|Color\(red:' Sonori --glob '!Design/**'`，命中即失败。

## AX：标识符、标签、给其他 agent 的约定
- **identifier 命名：** `sonori.<区域>.<元素>[.<id>]`，例如：
  - `sonori.lineup.row.<speakerID>`
  - `sonori.lineup.row.<speakerID>.mute`
  - `sonori.autoReceive.toggle`
  - `sonori.settings.platform.<platform>`
  - `sonori.capsule.open`
  
  identifier 用常量集中写在 `Design/AXID.swift` 里，测试和 agent 都引用这个文件。（这和 GB 用 `data-component=` / `data-*` 做语义钩子的思路一致。）
- **label：** 每个纯图标按钮必须有 `.accessibilityLabel`，写成「动作 + 对象」，比如「静音 Alice」。状态用 `.accessibilityValue` 表达（「已开启」「正在说话」）。整行用 `.accessibilityElement(children: .combine)`。
- **不只靠颜色：** 说话中、错误这类状态，除了颜色还要有图标或文字。
- **键盘：** 所有可点元素都能用 Tab 聚焦，并支持 `.keyboardShortcut` / `.onKeyPress`（↑↓ 选行，空格切换）。
- **给 agent 的约定：**
  - 改 UI 前先读本文件和 Theme.swift。
  - 不新增数字字面量。
  - 新元素必须带 AXID 和 label。
  - 提交前跑 CI 的 rg 检查，并对四种 Preview 截图。

## 对各切片的影响
- **S6 lineup：** 用 `SonoriRow`，行高 32，头像 24，名字用 `Theme.Font.body`，平台 / 状态用 `.secondary` 的 13pt。行内操作按钮 28×28，悬停时才显示（键盘聚焦时也要显示）。每行带 AXID。
- **S7 auto-receive：** regular 尺寸的 Toggle，整行可点（≥28）。状态切换用 `Motion.normal`。开启 / 关闭写进 accessibilityValue。
- **S8 文案与无障碍：** 按上面 AX 一节逐项验收：标签、增强对比度、减少动态效果、键盘、不只靠颜色。
- **S1–S5 回扫：** 跑 CI 的 rg 检查，把命中项替换成 token；capsule 和设置页优先。

## 与 cursor-design-language.md 的差异
- **行 / 卡片圆角 8 → 6：** 新增 6 这一档（GB base），8 留给卡片。
- **动效：** 新增 0.10s 和 0.30s 两档（GB）。
- **列表行高：** 原来的 32 是推断，现在有依据——GB 的 lg 是 32、base 是 28。
- **新增：** 禁用不透明度 0.4（推断）、悬停 / 按下 8 / 14%（GB 的背景层级）、选中 15%（推断）。
- **不变：** 正文 13 和点击区 28 已被 GB 实测值证实。
