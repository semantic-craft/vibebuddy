# Cursor 设计语言调研 → Sonori 落地（2026-10-12）

来源说明：以下数值全部来自 cursor.com 线上 CSS（`/marketing-static/_next/static/chunks/*.css`，2026-10-12 抓取）和 cursor.com/design 页面脚本。cursor.com/brand（品牌规范）页面存在，但内容由 JS 渲染，没能抓到正文。Cursor 编辑器本体的 UI 尺寸没有公开文档。标「推断」的条目是推断，不是来源原文。参考图：`cursor-ref/cursor-og.png`、`cursor-ref/cursor-home-asset.png`。

## 1. Cursor 设计特征（附来源）
| 项 | 来源里的值 | 来源 |
|---|---|---|
| 字体 | 正文 `CursorGothic`（自研，回退 system-ui）；标题 `cursorDisplay`；代码 `cursorMono` / `berkeleyMono`；衬线 `EB Garamond`；图标字体 `CursorIcons16`（16px 栅格） | https://cursor.com （CSS） |
| 字重 | 300 / 400 / 500 / 600 / 700 | 同上 |
| 产品 UI 字号 | `text-product-sm` 11px、`text-product-base` 12px、`text-product-lg` 13px，行高约 1.27–1.33。这是官网里模拟编辑器界面用的字号，**推断**与编辑器本体接近 | 同上 |
| 营销正文字号 | sm 14px、base 16px（行高 1.5）、md-sm 18px、md 22px、3xl 30px、4xl 36px | 同上 |
| 间距 | 基础单位 4px（`--spacing:.25rem`）；栅格 `--g`=10px（xs 2.5、sm 5、md 10、lg 15、xl 20、2xl 30）；纵向节奏 `--v`=22.4px | 同上 |
| 圆角 | 2 / 4 / 8 / 12 / 16 / 24px（2xs…3xl），卡片常用 `radius-lg` 8px + 1px 细边框 | 同上 |
| 颜色 | 暖中性色：浅色背景 #f7f7f4，前景 #26251e；深色背景 #14120b，前景 #edecec。品牌强调色 #f54e00（橙），另有绿色 #34785c。次要文字是前景色加不透明度：60%（sec）、50%（mid）、40%（tertiary）。边框是前景色的 2.5%–60%。卡片分 4 级逐级加深 | 同上 |
| 主题 | cursor-light、cursor-dark、色盲友好版、高对比版；默认跟随系统 `prefers-color-scheme` | https://cursor.com/design （脚本） |
| 动效 | 默认 150ms，`--duration` 140ms，慢速 250ms；曲线 ease-in-out (.4,0,.2,1)，另有 spring (.25,1,.5,1) | https://cursor.com （CSS） |
| 按钮/控件高度 | 来源里**没有**明确的 token，不编数字 | — |
| 面板/列表 | 来源只能看到卡片 = 填充色 + 细边框，悬停时边框加深（`card-hover-border`= border-02）。更细的列表行高没有数据 | 同上 |

## 2. Sonori 借鉴哪些、不借鉴哪些
**借鉴**
- 克制、低饱和的中性色，层级靠不透明度区分（60/50/40%）→ 直接对应 SwiftUI 的 `.secondary` / `.tertiary`，和 HIG 一致。
- 「填充 + 细边框，悬停边框加深」的卡片，适合 lineup 的说话人行。
- 动效又短又快（140–250ms ease-in-out），和 macOS 菜单栏弹窗的手感一致。
- 四套主题的思路 → 支持浅色/深色、「增强对比度」和「降低透明度」。
- 图标统一 16pt 栅格。

**不借鉴**
- 自研字体 CursorGothic：HIG 要求用 SF Pro，用系统字体才能拿到 Dynamic Type 和本地化支持。
- 产品 UI 的 11–12px 字号：比你的规则（正文 ≥13pt）小，也小于 macOS 默认正文 13pt。只把 13px 这一级当作下限参考。
- 橙色 #f54e00 做强调色：Sonori 用系统 `accentColor`，尊重用户在系统设置里选的颜色。品牌色最多出现在图标里。
- 暖色固定背景 #f7f7f4 / #14120b：Pearl 外观用系统材质（`.regularMaterial` / `.popover`），硬编码颜色会和毛玻璃冲突。
- 10px 栅格：macOS 习惯 4/8 栅格，改用 4 的倍数。

## 3. 具体 token（SwiftUI）
| Token | 值 | SwiftUI |
|---|---|---|
| 正文 | 13pt 常规 | `.font(.body)`（macOS 默认 13pt） |
| 次要/说明文字 | 13pt，颜色降一级；不用 11pt | `.font(.body).foregroundStyle(.secondary)` |
| 标题 | 13pt 半粗 / 15pt | `.headline` / `.title3` |
| 最小字号 | 11pt，只用于角标或时间戳（`.caption`）；正文禁用 | 代码审查里卡住 |
| 字重 | 400 / 500 / 600 | `.regular` `.medium` `.semibold` |
| 间距 | 4 / 8 / 12 / 16 / 20 | `enum Space { 4,8,12,16,20 }`，用于 `padding` / `spacing` |
| 圆角 | 小控件 4、行/卡片 8、弹窗内分组 12 | `RoundedRectangle(cornerRadius:, style: .continuous)` |
| 控件 | 常规尺寸 | `.controlSize(.regular)`；禁止 `.small` / `.mini` |
| 点击区 | ≥28pt | `.frame(minHeight: 28)` + `.contentShape(Rectangle())` |
| 列表行高 | ≥32pt（**推断**：28pt 点击区 + 上下各 2pt） | `.frame(minHeight: 32)` |
| 图标 | 16pt SF Symbols | `.imageScale(.medium)` / `.font(.system(size: 16))` |
| 颜色 | 系统语义色 | `.primary` `.secondary` `.tertiary`、`Color.accentColor`、`.separator` |
| 卡片 | 填充 + 1px 边框，悬停时边框加深 | `.background(.quaternary.opacity(0.5))` + `.overlay(stroke(.separator))`，`onHover` 切换 |
| 动效 | 0.15s ease-in-out，慢的 0.25s；开启「减少动态效果」时关掉 | `.animation(.easeInOut(duration: 0.15))`，`@Environment(\.accessibilityReduceMotion)` |

## 4. 对 S6–S8 的影响，以及 S1–S5 的回扫
- **S6 lineup**：说话人行用 ≥32pt 行高、16pt 平台图标、名字 `.body`、平台/状态 `.secondary`（不用 `.caption`）。用卡片式悬停反馈，行间距 4。
- **S7 自动接收**：开关用 `.controlSize(.regular)` 的 Toggle，整行可点（≥28pt）。状态变化用 0.15s 淡入淡出，并照顾「减少动态效果」。
- **S8 文案与无障碍**：说明文字写短，保持 13pt，不靠缩小字号塞内容。每个图标按钮都要有 `accessibilityLabel`。检查增强对比度和深色模式；颜色不能是唯一的信息来源（参考 Cursor 的色盲主题）。
- **回扫 S1–S5**：全局搜 `.caption`、`.footnote`、`size: 1[0-2]`、`.controlSize(.small/.mini)`、`frame(height: <28)`、硬编码 Color。逐个改成上面的 token；时间戳一类角标可以保留 `.caption`。capsule 和设置页（见 settings-summary.png）优先处理。
