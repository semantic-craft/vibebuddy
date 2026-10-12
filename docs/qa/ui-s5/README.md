# S5 设置重组验收

PR：[#36](https://github.com/semantic-craft/sonori/pull/36)。受验代码：`5addca1`（后续仅补交接与本记录的 PR 链接）。分支：`codex/ui-s5-20261012`。仅在本分支独立 clone 工作；无安装、真实来源或真实凭据验收。

## 交付范围

- 原生 `NavigationSplitView` 三页：通用、来源、声音与摘要。旧 `summary` 页签恢复到合并页。
- 通用：自动播报、勿扰时段、全局朗读方式与语言、胶囊、登录启动；隐藏菜单栏图标收进高级。
- 来源：现有五个平台的徽标、状态、开关；详情可连接、断开、修改 S4 平台默认。声音与规则继承解析、接收和播放流程不重写。
- Yobiru 开关使用唯一新增可选字段 `SourcePreferences.yobiruEnabled`；旧数据缺失时启用，停用保留连接，恢复静默补收。
- Grok/Yobiru 确认账号、会话平台手选 sheet；原有全局候选发现仍需用户确认，不实施 S7 自动接收或清理。
- 服务每行一个连接 sheet，无保存按钮。Key 配置后自动测试；摘要模型、地址结束编辑自动应用；首次允许目标地址发送正文需隐私确认。摘要地址与千问区域在高级。
- 连接测试只使用固定示例，不抽取收件箱正文。`--ui-smoke-test` 下两个连接 sheet 明确跳过网络测试，只操作内存凭据。

## 验证

```sh
swift build
swift test
bash scripts/build-app.sh
open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview
```

- `swift build`、`swift test` 和 release 打包通过。
- XCTest：145 项，8 项原有环境/显式 opt-in 跳过，0 失败；Swift Testing：45 项通过。
- 新增仅两项逻辑回归：旧摘要页签恢复；Yobiru 停读、连接保留、持久化、恢复静默和旧字段缺失兼容。
- 冒烟只调整迁移后的摘要页签与连接按钮定位（`M6SmokeAcceptance`）；`ShellSmokeAcceptance` 未改动。
- 最终打包 PID **27695** 原生冒烟 **47/47 passed**，无失败、无跳过，见 [smoke.json](smoke.json)；上一轮 PID 23613 同样 47/47。
- 一次全量测试中既有 `MenuBarShellTests.testReopenedNonMainWindowKeepsDockWhileOtherWindowCloses` 在关闭最后窗口时观察到 `.prohibited` 而非 `.accessory`；单项立即复跑通过，未改此测试或窗口策略。最终完整 `swift test` 复跑 0 失败（61 Core + 84 App XCTest），未用单项结果替代全量；失败摘录保留在 [test-initial.log](test-initial.log)。
- 首次 PID 18385 的搜索焦点检查失败：当时手动打开设置与自动冒烟同时进行，记录显示搜索前窗口是设置；该轮保留为 [受干扰记录](smoke-interrupted.json)，不计为通过。
- 早期界面复查发现旧隔离模式仅替换凭据，声音测试仍尝试联网；仅固定示例与无效 fixture Key 得到服务拒绝。现已在 S5 连接 sheet 内跳过隔离网络测试；未用真实 Key，未验证真实服务连通。

## 界面实看

截图均来自最终打包 PID 27695，验收后已退出该隔离进程。下列均为隔离 fixture 窗口，不是日常来源或真实服务截图。通过原生 AX 与鼠标检查切页、平台详情、候选 sheet、规则即时变化、服务连接 sheet；未宣称 VoiceOver、人耳听感、深色模式或真实账号接入通过。

| 页面 | 截图 |
|---|---|
| 通用 | [general.png](general.png) |
| 来源列表 | [sources.png](sources.png) |
| 平台默认 | [platform-defaults.png](platform-defaults.png) |
| 手选会话 | [session-sheet.png](session-sheet.png) |
| 声音与摘要 | [services.png](services.png) |
| 声音连接 sheet | [voice-sheet.png](voice-sheet.png) |
| 摘要连接 sheet | [summary-sheet.png](summary-sheet.png) |

实测摘要确认先取消时保留原配置，允许后清空输入；同一地址再次连接不再弹确认。把模型改为 `fixture-model` 后 Tab 离开字段，已核对 PID 27695 临时 `inbox-v1.json` 的模型立即更新。声音连接 sheet 同样清空输入并显示“未测试真实服务”。

## HIG 对照

采用系统侧栏、分组表单、列表、Picker、Toggle 和 sheet；标签以文字和符号表达状态，隐藏菜单栏继续保留 Dock 入口；长说明改为单行 footer，权限范围留在首次发送确认。参考 Apple [Settings](https://developer.apple.com/design/human-interface-guidelines/settings)、[Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars)、[Layout](https://developer.apple.com/design/human-interface-guidelines/layout)、[Writing](https://developer.apple.com/design/human-interface-guidelines/writing)、[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility)、[The menu bar](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar)。
