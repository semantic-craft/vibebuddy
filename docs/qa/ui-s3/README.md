# S3 菜单栏与历史弹出层

范围：[UI-PLAN 第三节 2 / S3](../../UI-PLAN.md)。仅展示与已有动作接线；播放控制器只新增只读待播数量，没有修改来源、播放管线或存储格式。

- 菜单内容宽 300pt，最近六条显示平台、S2 显示名、标题与相对时间；点击调用既有入队方法，右键可复制原文或打开阵容／来源设置。
- 待播数排除当前任务；多于一条时显示清空，沿用 `removePending(except:)` 保留当前播放。
- 勿扰的手动开关没有截止时间，显示「勿扰」；计划时段显示实际配置的「勿扰到 HH:00」。未增加定时勿扰语义。
- 历史从阵容分段移至工具栏／菜单栏共用的 popover，先取全局最近 50 条，再按平台、状态和搜索筛选；保留原文、摘要、已读状态与重播。
- 底部采用原生 SwiftUI 按钮与 `.keyboardShortcut`；快捷键图例由系统应用菜单绘制，窗口式弹窗不手写符号。`MenuBarExtra` 保留 window 样式。

## 验证

受验产品代码为 `ebe2124`；随后提交仅补文档链接与此版本标记。

- 最终 `swift build`、`swift test`、`bash scripts/build-app.sh` 通过。
- XCTest 138 项，8 项按既有条件跳过，0 失败；Swift Testing 45 项，0 失败。新增 `testPendingCountExcludesActiveAndClearKeepsItPlaying`，使用 stub 合成器和内存凭据。
- 最终 PID `90047` 原生冒烟：46 通过、0 失败、1 跳过（宿主未授予前台或 keyWindow，`searchShortcutFocusesText` 未验收）；[原始三态结果](smoke.json)。
- 隔离原生冒烟使用 `--ui-smoke-test --lineup-preview`；仅替换因分段和更多按钮移除而失效的两处 M6 冒烟标识断言。
- Computer Use 已验证：点击两条 fixture 回报入队后出现待播计数；清空后该行消失；点击和 ⌘⇧D 切换勿扰；Cursor 右键菜单存在三项动作，平台默认入口打开来源设置；阵容工具栏打开历史，可搜索并按 Cursor 筛选；Tab／方向键选中后显示原文、已读操作和重播入口。

## 截图说明与边界

菜单内容截图使用隔离 App 中临时的原生窗口承载相同 `MenuBarPanel`，用于检查布局、菜单项绘制与点击；不冒充从系统状态栏展开的完整截图。临时承载代码不进入提交。历史截图及筛选使用隔离 fixture。

![菜单内容：勿扰与两条待播](menu-queue.png)

![最近回报右键菜单](context-menu.png)

![最终版本历史弹出层：Cursor 筛选与原文](history.png)

自动化与截图不代表真实来源、真实服务、人耳听感或 VoiceOver 验收；这些仍留在 #9。
