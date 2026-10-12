# S9 阵容展示打磨

2026-10-13，独立 clone `ui-s9`，分支 `codex/ui-s9-20261012`。范围以用户本轮六项要求为准；基线 UI-PLAN 尚无 S9 行，本次补入。仅修改展示，PlaybackController 只读暴露既有试听状态，不改接收、播放流程或数据格式。

## 验证摘要

- `bash scripts/check-design.sh`、`swift build`、`swift test`、`bash scripts/build-app.sh` 通过。
- 91 项 XCTest，0 失败、5 项既有跳过；46 项 Swift Testing 通过。只新增一项中文相对时间回归，覆盖 43 秒和 17 小时 27 分钟；不依赖真实会话。
- 隔离实例只用 `--ui-smoke-test --lineup-preview`，fixture 名册、临时收件箱和内存凭据；未安装 App，未读取真实来源。
- 最终隔离 PID `96889` 的原生冒烟结果与 S8 一致：46 passed、1 failed、0 skipped；失败为 `searchShortcutFocusesText`，不记作通过。没有更改 ShellSmokeAcceptance 或放宽断言。

## 六项核对

| 项目 | 结果 |
|---|---|
| 平台名与状态 | 显式 body；侧栏最小 260、理想 280pt（布局推断 token），长名称允许换行；隔离窗口显示完整 Antigravity CLI |
| 相对时间 | 阵容、菜单栏及平台状态共用 zh-Hans RelativeDateTimeFormatter；持续刷新；显示“17小时前”“秒钟前”。历史列表本来使用绝对时刻，保持原语义 |
| 停止试听 | 阵容底部仅在既有试听状态有效时出现一个停止入口，停止后消失；移除检查器重复的播放状态，闲置时不残留“已停止试听” |
| 历史工具栏 | 原生按钮使用 primary 前景色、图标与“历史”文字、help；实际点击可打开最近 50 条弹出层 |
| 底部状态 | 保持 body（高于 meta 下限），允许换行并增加底部间距；“离线补收 1 条，未自动朗读。”完整显示，AX 值保留全文 |
| 点击区 | 星标已有共享 IconButton → hitArea 28×28；行主按钮最小 32pt，普通按钮沿用 RegularButtonStyle，历史和阵容操作标签有 hitArea；未重复实现 |

## 截图与边界

[阵容](lineup.png)和[检查器](inspector.png)为本轮隔离 App 的实际窗口，只有 fixture 数据；[历史](history.png)证明入口可打开（窗口截图只包含弹出层落在阵容窗口内的部分）。组件 Preview 另通过 NSHostingView 渲染：[浅色](light.png)、[深色](dark.png)、[增强对比度外观](contrast.png)、[大字号环境](large-text.png)。大字号环境在本机没有放大 macOS 系统字体，不作为实际大字体验通过证据。组件图不代替完整 App 的系统辅助功能验收。

已核对 Apple HIG 的 [Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars)、[Layout](https://developer.apple.com/design/human-interface-guidelines/layout)、[Writing](https://developer.apple.com/design/human-interface-guidelines/writing)、[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility)、[Settings](https://developer.apple.com/design/human-interface-guidelines/settings)、[菜单栏](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar)原始 DocC 内容。保留原生容器、语义颜色和既有动作。

VoiceOver 完整操作、系统大字号与增强对比度全流程、人耳听感和真实来源继续留 #9。本文件仅保存摘要与截图，不提交完整测试日志。
