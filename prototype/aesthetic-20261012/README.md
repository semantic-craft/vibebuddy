# Sonori · 现代审美原型

三版静态候选已出，**等用户选定外观，再拆小 PR 做原生实现**。本轮沿用 A（菜单栏骨架）+ B（阵容卡片墙），不恢复旧 C 的常驻 HUD，不改产品功能。名称 Pearl / Graphite / Studio 用来避免和旧 A/B/C 混淆。

## 打开与比较

在仓库根目录执行，或直接双击对应 HTML。无需安装、构建前端或启动服务：

```sh
open prototype/aesthetic-20261012/index.html
```

- [Pearl · 原生轻量](pearl.html)：侧栏导航 + 按部门分组的轻卡片，最接近日常 macOS 小工具。
- [Graphite · 开发者工作台](graphite.html)：顶部检索 + 紧凑双列卡片 + 固定播报检查器，强调快速扫描。
- [Studio · 部门声场](studio.html)：部门纵栏 + 声卡 + 底部播报条，让团队分工先于单个智能体。

若使用限制 file:// 的浏览器工具，可运行 `python3 -m http.server 8765 --bind 127.0.0.1 --directory prototype/aesthetic-20261012`，然后访问 `http://127.0.0.1:8765/`。本轮比较页使用该本地服务，Ctrl-C 可结束服务。

页面顶部切六种场景，底部或 ← → 切版本，并保留当前场景。`index.html?variant=graphite&scene=sources` 可直接定位；variant 为 `pearl / graphite / studio`，scene 为 `lineup / empty / reports / voices / sources / capsule`。输入框中的方向键不切版。

这是本地 HTML/CSS/JS 画板：所有数据为虚构示例，无外部字体、图片、包依赖、网络调用、音频、凭据或持久化。搜索、侧栏、暂停/勿扰外观及胶囊关闭仅在内存中演示；连接、试听、预设包等按钮会提示“仅为外观示意”。历史和部门导航只表达位置，没有在本轮实现对应流程。`⌘L / ⌘,` 是未来原生入口标注，浏览器不劫持这些快捷键。

## 三版差异与代价

| 维度 | Pearl（推荐） | Graphite | Studio |
|---|---|---|---|
| 布局 | 侧栏 + 部门横向分组 | 检索 + 双列卡片 + 右侧当前播报 | 三列部门，每列纵向声卡 |
| 气质 | 冷白、系统蓝、克制阴影 | 石墨灰、微边框、低饱和紫 | 暖白、低饱和绿、编辑台式留白 |
| 菜单栏 | 当前回报有轻底色，历史退后 | 当前回报与历史靠分隔线分层 | 稍宽面板、左侧强调线 |
| 设置 | 熟悉的左侧导航与分组列表 | 更窄导航与紧凑行 | 顶部导航，单页集中阅读 |
| 优势 | 易读、易学、可渐进替换 | 多智能体扫描快，适合键盘用户 | 部门关系最直观，团队有辨识度 |
| 代价 | 部门较多时纵向滚动较长 | 小字与边框需要更仔细的对比度验收；常驻检查器占宽度 | 部门人数不均时留白明显；窄窗要改为纵排 |

每版包含相同的六人阵容（含两个同名助手）、未连接状态、播报状态、两种菜单栏状态、声音/来源设置和胶囊。不同场景是独立构图，不模拟一份同步中的真实数据：例如来源页只展示一个连接示例。

### 推荐默认版：Pearl

- **UX**：保留 A 的轻入口、B 的人物识别，把“是谁 / 用什么声音 / 当前状态”分三层。来源不再重复显示；空部门收成一行。代价是更长的分组滚动，可借 Graphite 的行距收紧。
- **DX**：首批可在现有 SwiftUI 视图内调整字体、间距和表面层级；不需要 WebView、状态重构或新存储。Pearl 的新侧栏属于可选外壳变化，建议先保留现有顶部阵容/历史分段，待小 PR 单独评估，避免双重导航。
- **AX**：文字状态与图形并存、按钮有名称、焦点可见、Esc 收起侧栏后回到发起按钮。最终使用系统语义色与原生控件；HTML 的对比度检查不等于 VoiceOver、系统放大、减少透明度验收。

## 实际 App 反思

基线为已合并的 `dedb8c6`（[PR #27](https://github.com/semantic-craft/sonori/pull/27)）。本轮从当前独立工作区构建，启动 **PID 80158**：

```sh
swift build
bash scripts/build-app.sh
open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview
```

请求中的 `--lineup-preview` 单独使用不能保证隔离，故按仓库要求补上 `--ui-smoke-test`。已核对入口使用临时收件箱、来源 fixture 与内存凭据。没有手动测试云端连接或播放，没有读取真实来源/钥匙串。观察后已退出本轮隔离 PID 80158。

| 观察 | 本轮依据 | 原型回应 |
|---|---|---|
| 卡片头部来源名与来源标签重复，规则、提示音、连接状态密度相近 | 原生阵容及声音侧栏实看；[阵容截图](evidence/native-lineup.png) | 一个来源副标题，声音居中层，状态与提示音收底部；同名以来源作用域区分 |
| 宽窗口里部门底板铺满，内容集中在左侧，空部门也占较大块面积 | 刚启动时看到“未分组 0 位”；冒烟完成后 fixture 变为 1 位，保存截图为后者 | 限定内容宽度；空部门一行；Studio 另试纵栏布局 |
| 当前音色在侧栏顶部和下方完整列表出现两次；说明与“已停止试听”散在两个区域 | 声音选择器原生实看及 AX 树 | 当前选择独立呈现，可用与待配置分开；临时反馈收敛为一处 |
| 声音页服务商均为同权重长行，“系统声音可离线播放”落在底部注释 | [声音设置实看](evidence/native-voices.png) | “本机可用”独立分组；在线服务固定列对齐，保留 Edge 发送说明 |
| 来源页多个已选来源、发现开关、禁用刷新与确认按钮同时出现，下一步不够突出 | [来源设置实看](evidence/native-sources.png) | 自动发现关闭态只突出下一步；已确认与候选分开，保留显式确认语义 |
| 菜单栏空态只有状态/暂无回报，当前回报与最近进展依赖间距分层 | **仅源码审查** `MenuBarPanel`，未完成原生面板视觉观察 | 空态给“选择来源”，有回报先突出当前任务，再列最近进展 |
| 胶囊已有单行、关闭、4 秒收起、非激活窗口 | **源码 + 本轮原生冒烟**，未完成持续视觉观察 | 保持行为，只比较文字权重与表面，绝不恢复常驻 HUD |

Computer Use 已操作阵容、声音侧栏、通用/声音/来源设置。尝试关闭窗口后定位系统菜单栏，接口返回 `noWindowsAvailable`；SystemUIServer 绑定超时，未获得可操作的 Sonori 菜单栏附加项。短暂胶囊在冒烟内出现并关闭，未捕获为可复核视觉截图。上述两项是本轮观察缺口，不能宣称“全部原生状态看过”。不能根据截图断言动效缺失或实际对比度不合格；动效观感与原生材质仍待选定后的复验。

## HIG 与参照取舍

2026-10-12 查阅原始页面；下述是本轮设计判断，不是官方对 Sonori 的认证。已有 [仓库研究笔记](../../docs/research/beautiful-design-github-repos.md) 只作线索，不沿用其中星数、排名或快捷键建议作为当前事实。

| 参照 | 借鉴 | 本轮取舍 |
|---|---|---|
| [Apple HIG · The menu bar](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar) | 稳定的系统入口、熟悉的快捷键、菜单栏符号 | HIG 默认偏好菜单，复杂内容才适合面板；Sonori 已含播放与回报列表，保留现有 `.window` 方向。图标最终用系统模板符号，HTML 字形只是占位 |
| [Apple HIG · Materials](https://developer.apple.com/design/human-interface-guidelines/materials) | 材质表达功能层与内容层，保证文字可读 | 内容卡片保持实色，避免每张卡都“玻璃化”；原生只在导航/浮层按系统版本使用合适材质，兼容 macOS 14，不以升级系统为前提 |
| [Apple HIG · Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility) | 可读文字、充分对比、色彩以外的状态线索 | 已连接/未连接/播报中写成文字；高对比媒体查询提升边框，静止波形不连续闪动；未来仍做原生 VoiceOver 与键盘验收 |
| [macOS 开源应用目录](https://github.com/serhii-londar/open-source-mac-os-apps) | 伴侣工具的轻窗口与菜单栏常驻形态 | 目录是寻找实例的入口，不代表目录中每个 App 都优质；不复制任何 App 的代码、图标或完整布局 |
| [shadcn/ui](https://github.com/shadcn-ui/ui)、[官方 dashboard](https://ui.shadcn.com/examples/dashboard) | Graphite 的中性色、细边框、紧凑信息层级 | 仅取视觉语言，不带入 React、CSS 框架或 Web 依赖；不把整窗黑底当作“现代”的唯一答案 |
| [cmdk](https://github.com/pacocoursey/cmdk)（当前重定向至 dip/cmdk） | 明确的检索入口和键盘可发现性 | 不新增命令盘、不发明全局 ⌘K；沿用 Sonori 已有快捷键，HTML 仅演示 Tab / Esc 与搜索 |

间距以 4/8 的节奏组织，卡片间 12–20、内容留白 20–30，作为本轮候选数值而非 HIG 硬性尺寸。原生实现应使用系统字体及语义大小，而不是机械移植 CSS 像素。透明材质/动态配色/长标题的可读性需要独立检查。

## 验证与证据

- `swift build` 通过（debug 14.22 秒）；`bash scripts/build-app.sh` 通过（release 27.73 秒、ad-hoc 签名验证通过），产物仅在本工作区 `dist/`。
- [本轮原生冒烟 JSON](evidence/native-smoke-80158.json)：47 项，46 passed / 0 failed / 1 skipped。跳过 `searchShortcutFocusesText` 的原因是前台/keyWindow 环境不满足；跳过不算通过。未运行 `swift test`，本轮仅原型与文档。
- 浏览器逐一打开 3 × 6 场景，检查标题、页面主体、按钮名称和水平溢出，见 [记录](evidence/browser-checks.json)。桌面宽度 2320px；另在 900px、680px 检查收窄布局，见 [窄窗记录](evidence/narrow-checks.json)。浏览器工具禁止访问 file://，故视觉验收经本地 HTTP 完成，直接双击入口未做运行验收。
- 固定色值的次要文字/主表面对比度：Pearl 5.87:1、Graphite 7.94:1、Studio 5.37:1；只核对这三组，不代表所有控件或原生材质通过 AX 验收。
- 实际检查三版阵容、代表性菜单栏、声音/来源设置和胶囊截图；HTML 搜索区分同名 UI/Core，输入框方向键不切版，Esc 关闭侧栏后恢复焦点。
- 这些是 HTML 排版/演示检查，不是原生快捷键、VoiceOver、真实来源、真机听感或用户审美验收。原生菜单栏与胶囊视觉缺口见上。

### 截图索引

| 版本 | 阵容 | 菜单栏空态 | 有回报 | 声音设置 | 来源设置 | 胶囊 |
|---|---|---|---|---|---|---|
| Pearl | [图](evidence/pearl-lineup.png) | [图](evidence/pearl-empty.png) | [图](evidence/pearl-reports.png) | [图](evidence/pearl-voices.png) | [图](evidence/pearl-sources.png) | [图](evidence/pearl-capsule.png) |
| Graphite | [图](evidence/graphite-lineup.png) | [图](evidence/graphite-empty.png) | [图](evidence/graphite-reports.png) | [图](evidence/graphite-voices.png) | [图](evidence/graphite-sources.png) | [图](evidence/graphite-capsule.png) |
| Studio | [图](evidence/studio-lineup.png) | [图](evidence/studio-empty.png) | [图](evidence/studio-reports.png) | [图](evidence/studio-voices.png) | [图](evidence/studio-sources.png) | [图](evidence/studio-capsule.png) |

## 选定后的实现拆分（建议，未授权进入实现）

1. **菜单栏层级与空态**：字体/间距、当前回报、下一步入口；原生复验安静/播报/勿扰与 ⌘L、⌘,。
2. **阵容卡片与声音侧栏**：去重复信息、同名辨识、空部门收敛、选中态；保持稳定身份与声音绑定逻辑。原型把试听收进侧栏，是否保留现有一键试听应由用户选择，不默默删除。
3. **设置排版**：声音/来源分组与状态对齐；保留现有四页、Edge 确认、来源显式确认。来源开关在画板中是标签，原生仍须保留可操作的开关。
4. **胶囊与无障碍收尾**：仅外观与有限过渡；复验不抢焦点、当前 Space、4 秒关闭、减少动态效果、增加对比、VoiceOver。新侧栏若选中，单独小 PR，避免和前三项混做。

每个实现 PR 都做受影响界面的原生检查；不扩存储、不建测试框架、不将本目录 JS/CSS 带进 App。本 PR 只交付候选与记录，不合并；用户选择可混搭，不等于提前批准所有布局变化。
