# S1 隔离复验（2026-10-12）

范围为 [UI-PLAN S1](../../UI-PLAN.md)，基线 `94fbe28`，本 PR 的三个 Swift 文件；macOS 27.0.1、当前主机原生 SwiftUI。进度只见 [HANDOFF](../../HANDOFF.md)。

## 改动与边界

- 声音侧栏从固定 380 点的 HStack 子视图改为 `.inspector`（320–440 点，理想 380 点），系统分配主区与检查器空间；去掉手工滑入动画和重复材质背景，保留完成、Esc、搜索与音色动作。
- 设置从手工 HStack 分栏改为 `NavigationSplitView`；页面身份随选择切换，禁止动画，Form 使用原生背景。四页内容、窗口 ID、按钮标题和保存行为保持现有实现。
- `PearlAppearance.swift` 只有语义颜色、卡片和标题，无自定义转场；本次只移除设置与检查器使用处的多余背景，不全局改样式。
- 未增加业务逻辑或测试框架，未改 `ShellSmokeAcceptance`。真实来源、凭据、播放管线、存储与 S2–S8 均不在本次改动内。

## 工程与隔离检查

非 login shell、未加载开发凭据：

```sh
swift build
swift test
bash scripts/build-app.sh
open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview
```

- build、test、ad-hoc 打包/签名验证通过。
- XCTest 134 项，8 项显式跳过，0 失败；Swift Testing 45 项通过。跳过项是 opt-in 的真实来源及人耳播放验收，未开启。
- 隔离 PID **45373**：[47/47 原生检查通过](smoke.json)，无失败、无跳过。包含设置标题切换、摘要控件、搜索焦点、窗口复用及菜单栏/Dock 生命周期。
- 修复前基线隔离 PID 36077 在 `M6SmokeAcceptance.identifiers → NSHostingView.accessibilityChildren → SwiftUI focus/layout` 卡住，未生成结果；停止该隔离进程后复验修复版本可完成。该采样不能单独证明 Pearl 背景是镜像问题的根因，也未取得基线镜像画面。
- 本轮全部界面操作在上述隔离实例完成，结束后退出该 PID；没有安装 App。

## 界面重放与截图

1. 运行上面的双参数隔离入口，等 PID 对应的冒烟 JSON 生成。
2. 打开阵容，在系统 Window → Move & Resize → Top Left 缩窗。搜索「同名」，点击卡片打开声音检查器，再点「完成」。下面两张截图为同一个 **1281 × 670 点**窗口，主区随检查器开关重新分配宽度，右侧完成/调整/筛选/音色按钮均在窗口内。列表超出高度的部分通过滚动访问。
3. 再次打开检查器，Esc 可关闭；既有冒烟检查确认 ⌘F 搜索焦点。
4. ⌘, 打开设置；鼠标切换通用 → 摘要 → 来源 → 声音服务商，再连续切换八次（通用、摘要、来源、声音服务商、摘要、通用、声音服务商、来源），标题与内容一致，无镜像或空白。没有填写或测试服务凭据。

| 检查器关闭，主区展开 | 检查器打开，主区收窄 |
|---|---|
| ![关闭检查器](lineup-closed.png) | ![打开检查器](lineup-inspector.png) |

| 通用 | 摘要 |
|---|---|
| ![通用设置](settings-general.png) | ![摘要设置](settings-summary.png) |

| 声音服务商 | 来源 |
|---|---|
| ![声音服务商](settings-voices.png) | ![来源设置](settings-sources.png) |

截图仅含隔离 fixture；卡片墙、长文案及保存按钮留给后续切片。未将本轮浅色模式与 AX 控件检查当作完整 VoiceOver、深色模式或最低系统版本验收。

## 平台依据

按 Apple HIG 核对 [菜单栏](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar)、[Settings](https://developer.apple.com/design/human-interface-guidelines/settings)、[Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars)、[Layout](https://developer.apple.com/design/human-interface-guidelines/layout)、[Writing](https://developer.apple.com/design/human-interface-guidelines/writing)、[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility)：采用系统容器、保留设置快捷键与可读标签，由布局适应可用空间。本次不更改后续切片的产品结构。
