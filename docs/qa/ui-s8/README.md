# S8 文案与辅助功能收尾

2026-10-13；独立 clone `ui-s8`，分支 `codex/ui-s8-20261012`，基线 `d8955fe` 含已合并 S1–S7；实现提交 `248696f`，交付 [PR #47](https://github.com/semantic-craft/sonori/pull/47)。仅展示、文案和焦点；AppModel、PlaybackController、OnboardingController 的变化仅为用户可见字符串或胶囊显示名，不改变接收／播放或存储格式。

## 验证

- `bash scripts/check-design.sh`：通过，全部 App Swift 文件扫描，零排除。
- `swift build`：通过。
- `swift test`：153 项 XCTest，0 失败，8 项既有跳过；46 项 Swift Testing 通过。只新增账号／不可用音色原始 ID 泄露的展示回归；移除只服务于死代码的旧测试，同步 Yobiru 文案断言。
- `bash scripts/build-app.sh`：通过，当前 clone 内的 ad-hoc 签名包，未安装。
- 隔离冒烟：46 passed / 1 failed（`searchShortcutFocusesText`），0 skipped；PID 72986，结果见 [smoke.json](smoke.json)。不把失败记为通过。

首次隔离冒烟 [smoke-initial.json](smoke-initial.json) 为 PID 54425、46 passed / 1 failed（搜索焦点），保留原始结果。尝试菜单快捷键调用和菜单验证等待后仍未通过；这些尝试全部撤回，保留原事件投递与焦点断言，未放宽为通过或跳过。尝试加入进程内焦点对象读取后，隔离冒烟回调曾崩溃，也已撤回。真实键盘另用 UI 检查；该自动焦点验证缺口延续 S6。

## AX 逐项核对

| DESIGN-SPEC 项目 | 本轮证据 | 用户验收边界 |
|---|---|---|
| 动作 + 对象标签 | IconButton 集中提供 label、help、AXID；历史、平台返回和断开按钮明确对象 | VoiceOver 连续导航与朗读听感待确认 |
| 状态使用 value | 平台连接、选行、朗读／暂停、静音、钉住、自动朗读等使用 accessibilityValue；隔离 AX 树读到「未选择，自动朗读已开启，新接收的会话，里程碑朗读」 | 不把 AX 树读取当成人耳 VoiceOver 验收 |
| 整行 combine | 历史、候选、连接状态和行主按钮合并子项；行内独立动作保留 contain，避免合并后丢失按钮 | 真实辅助技术导航顺序待确认 |
| 不只靠颜色 | 平台状态图标 + 文字；选中加勾号；正在朗读和静音有图标／文字 | 深色模式完整产品界面待确认 |
| 键盘 | 继续使用原生 List、Button、Toggle、Picker；检查器不再在选行时抢搜索焦点；实测 ⌘F、Esc，以及搜索框 Tab 到列表后 ↑↓ 切换选中说话者与检查器 | 系统完整键盘导航下全部 Tab、↑↓、空格操作仍需用户完成；当前系统下设置页空格未观察到开关切换，不计通过 |
| 增强对比度 | 行在增强对比度时始终描边；输入框和胶囊使用增强描边 token，选中内容不强制覆盖系统前景色 | NSAppearance 组件预览不能替代系统 Increase Contrast 全流程 |
| 减弱动态效果 | 共享组件全部经 Theme.Motion.or；AccessibleMotion 同时禁用原生展开／检查器动画；设置切页本身无动画 | 实际系统设置下的动态效果待用户确认 |
| 字号与点击区 | body 13pt、meta subheadline 11pt；regular 控件，图标 hitArea 28×28、行最小 32；设计检查覆盖全部 App Swift 文件，无排除 | 系统字号设置、鼠标可点范围及最窄窗口实测待用户确认 |

## 截图

[隔离阵容与检查器](lineup.png)、[平台设置](platforms.png)来自本轮 PID 72986 的隔离 App，使用 fixture 名册。

组件 Preview 只使用常量和示例状态，不创建 AppModel，不连接来源、凭据或服务。四图均通过 NSHostingView 渲染同一个 `DesignPreview`，覆盖 SonoriRow、SonoriActionRow、IconButton、SectionHeader、EmptyState、输入框、自动接收开关、禁用／加载／错误状态。

- [浅色](light.png)
- [深色](dark.png)
- [增强对比度外观](contrast.png)：NSAppearance.accessibilityHighContrastAqua。
- [大字号环境](large-text.png)：dynamicTypeSize.accessibility3；本机 macOS 的系统字体未随该环境放大，不能作为大字体通过证据。

S8 保留 UI-PLAN 明确允许的短编号回退和高级身份详情；普通页面不再显示账号原始 scope、候选文件名、不可用音色 ID。账号序号只是当前名册中的展示标记，名册变化可重新编号，稳定身份与声音绑定不变。

## 设计依据

已读取 Apple HIG 原始文档（Apple DocC JSON 内容）：[菜单栏](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar)、[Settings](https://developer.apple.com/design/human-interface-guidelines/settings)、[Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars)、[Layout](https://developer.apple.com/design/human-interface-guidelines/layout)、[Writing](https://developer.apple.com/design/human-interface-guidelines/writing)、[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility)。沿用系统容器、语义颜色与键盘行为，短动词标签，状态同时有形状／文字。同步修正规范示例中旧 caption 和 small 的描述，尺寸下限不变。

待用户真机检查：**VoiceOver、深色模式、真实多平台来源、自动接收行为、字号与可点区域**。不安装，不读真实来源或凭据，不合并 PR。
