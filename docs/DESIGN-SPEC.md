# Sonori 现行设计规范

菜单栏常驻的小工具：任务完成或需要确认时按说话者规则提示或朗读。架构边界见 [ARCHITECTURE](ARCHITECTURE.md)，实现入口见 [AGENTS](../AGENTS.md)。

## 界面与行为

- 菜单栏面板：当前播报、播报模式切换（语音／静音简报／语音+简报）、暂停／跳过／勿扰、待播或待阅数和最近 3 条回报。进入静音简报模式时，菜单栏铃铛切换为带简报角标的专属图形并显示待阅数。关闭窗口不退出。
- 静音简报与便签栈（`BulletinPanel`）：支持「灵动岛微章」（贴合 MacBook 刘海下沿或外接屏顶边居中，点按展开便签栈）与「屏幕角落便签栈」（四角预设或自由拖拽停靠）互切，均保持不抢焦点（`canBecomeKey == false`）。每个会话最多占一张便签，同会话新回合原地翻新，同屏上限 3 至 4 张，超出部分折入 `+N 待阅` 角标；点击便签跳回原会话并将便签置为「已跳转」留存，不自动消失，点按右上角确认钮才归档。
- 阵容（⌘L）：平台与项目说话者列表，行内静音，右侧复用 `LineupVoiceDrawerView`。详情分声音、播报、对话、高级；音色、播报风格、播报篇幅三行逐项展开。
- 设置（⌘,）：复用独立窗口，平台页可直接打开同一说话者编辑器。平台默认与阵容共用配置，项目可覆盖。「关于」页提供程序版本、开源许可与软件更新状态。
- 打开阵容或设置时显示 Dock 图标，全部关窗恢复菜单栏常驻；顶部胶囊不抢焦点。
- 「当前组合」置顶并默认展开音色选择；播报风格按「纪实文体」与「角色口吻」分组点选并附补充风格要求，点击即刻生效，不设二次确认。即时设置显示当前值及继承来源（「跟随」）；平台行写「平台默认」，项目行才写「跟随平台默认」。
- 可见状态文字、按钮动作与 AX 值由同一个模型值推出；一行一个主动作，禁用控件写明原因。每个动作有自己的结果：失败写原因并给下一步，跨页结果走底部「操作结果」浮层并自清。接收、合成、播放各自报告状态。
- 标识用稳定身份与模型枚举，昵称与显示文案不驱动业务。关闭平台不展示其说话者；空状态给出可执行下一步，并按接入状态分支：回报不跨重启，没有回报不等于没接入，已接入的 Mac 不再被要求安装。

## UX：尺寸、密度、反馈、状态
- **字号：** 正文 13pt（`.body`，行高约 18）。标题 13pt 半粗（`.headline`）。分区标题 15pt（`.title3`）。次要文字仍是 13pt，只是颜色变浅。11pt（`.subheadline`）只用于时间戳和角标，不承载可操作的信息。**禁止 12pt 以下的正文。**
- **密度：**
  - 行高 ≥32pt，紧凑列表 ≥28pt。
  - 行内水平内边距 8，图标和文字之间 8。
  - 分组间距 12，弹窗外边距 12 至 16。
- **控件：** 统一 `.controlSize(.regular)`（macOS 约 22pt 高）。外层用 `frame(minHeight: 28)` 把点击区补足到 28；图标按钮做成 28×28 的方形点击区。
- **圆角：**
  - 小控件 / 徽标：4。
  - 行、输入框：6。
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
- **颜色：** 使用宣纸暖灰画布与卡片、系统语义色、`Color.accentColor` 及中国传统色（秋香／缃色作警示，赭石、花青、霁青、竹青、苍灰作来源标识），不引入冷蓝灰、刺眼橙、陶土色或企业亮蓝；页面保持纯平，不叠毛玻璃或卡片套卡片。

## 实现入口

平台原始 App 图标在 `platforms/macos/Sources/SonoriMacOS/Resources/`（来源见同目录 `NOTICE.md`）；品牌矢量路径在 `BrandPaths.swift`，渲染在 `SVGPathShape.swift`。Tokens 与平台品牌标识在 [Theme.swift](../platforms/macos/Sources/SonoriMacOS/Theme.swift)；六态菜单栏铃铛在 [SuzuGlyph.swift](../platforms/macos/Sources/SonoriMacOS/SuzuGlyph.swift)，状态栏项管理在 [SuzuStatusController.swift](../platforms/macos/Sources/SonoriMacOS/SuzuStatusController.swift)。使用共享间距与点击区，不在文档复制一份常量。

样式规则参考 Apple HIG、系统字体和本仓库 Theme。架构与构建验证入口为 `python3 scripts/check-architecture.py` 与 `scripts/check`；行为验证见 AGENTS。

## AX：标识符、标签、给其他 agent 的约定
- **identifier 命名：** `sonori.<区域>.<元素>[.<id>]`，例如：
  - `sonori.lineup.preview.<sessionId>`
  - `sonori.settings.platform.<platform>`
  - `sonori.settings.about.checkButton`
  - `sonori.capsule.panel`
  - `sonori.bulletin.notchBadge`
  
  identifier 在 `platforms/macos/Sources/SonoriMacOS/` 对应原生视图定义，测试与自动化使用同一标识。`.accessibilityIdentifier` 仅放在无障碍叶子元素上，绝不放在会遮蔽子元素标识的 `Group` 或外层包装容器上。
- **label：** 每个纯图标按钮必须有 `.accessibilityLabel`，写成「动作 + 对象」，比如「静音 Alice」。状态用 `.accessibilityValue` 表达（「已开启」「正在说话」）。整行用 `.accessibilityElement(children: .combine)`。
- **不只靠颜色：** 说话中、错误这类状态，除了颜色还要有图标或文字。
- **键盘：** 所有可点元素都能用 Tab 聚焦，并支持 `.keyboardShortcut` / `.onKeyPress`（↑↓ 选行，空格切换）。
