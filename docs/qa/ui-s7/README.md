# S7：短期会话自动接收与清理

2026-10-13，分支 `codex/ui-s7-20261012`，实现提交 `8de2b83`，[PR #45](https://github.com/semantic-craft/sonori/pull/45)。Refs #9。待复核，不合并。

## 行为与边界

- Codex／Cursor／Antigravity 各自默认开启「新会话自动接收」。旧全局候选发现开关仅用于手动确认模式，不再阻止短期平台自动接收。平台停用仍阻止扫描和读取，异步途中停用会丢弃结果；Grok／Yobiru 不自动确认。
- 新 profile 沿用 S4 声音继承，阵容显示「新」，首次选中查看时消除标记。手动断开会记住完整身份，避免下次扫描自动重连；手动接入可以解除。
- 以最近一次**新接收报告的 receivedAt** 为计时基准；重复报告不会延长寿命。无报告从 joinedAt 计时；旧档案两者都缺失时，以首次清理时间建立起点。满 7×24 小时归入「已结束」，满 30×24 小时移除 profile。
- 用户覆盖过声音或改名／分组／静音后永久豁免；当前钉住者复用 S6 ShellPreferences 豁免。旧档案的声音覆盖标记缺失时，沿 S4 视为显式设置、保守保留。取消钉住后恢复计时规则。
- 清理只改 profile／显示及历史名称元数据，不删报告、队列或连接，不写来源文件。保留连接检测后续新报告，重复历史不会复活 profile。历史名称和平台可读，重播按当前平台默认解析，不把临时重播 profile 加回阵容。
- 仅增加可选字段，快照版本仍为 3；不新增适配器或改变首次／恢复静默规则。

## 验证

- `swift build`、`swift test`、`bash scripts/check-design.sh`、`git diff --check`：通过。
- XCTest 153 项、8 项因真实服务／音频验收未启用而跳过、0 失败；Swift Testing 46 项、0 失败。跳过不代表真实服务通过。
- 新增 4 项必要测试：默认自动接收／继承／关闭／停用／显式断开／清理后恢复；三个短期平台与 Grok/Yobiru 边界及异步停用；7/30 天前一秒与恰好边界、钉住／覆盖豁免、重启历史保留与重播；无报告起点、新报告恢复、重复报告及旧偏好兼容。
- 原 M5 测试显式关闭自动接收，继续覆盖手动候选确认。仅调整 SourceSmokeAcceptance 中已失效的「发现不接收」断言为自动接收与首次静默；ShellSmokeAcceptance 未改。
- `bash scripts/build-app.sh`：release 构建与 ad-hoc 打包通过；只在此 clone 的 dist 生成，未安装。
- 最终隔离 PID **37301**：`open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview`；[smoke.json](smoke.json) **46/47 通过、1 失败、0 跳过**。失败是 S6 已记录的 `searchShortcutFocusesText` 自动投递焦点断言。本轮用 CUA 实际发送 ⌘F 并输入 `S7fixture`，AX 确认焦点在 `sonori.lineup.search` 且列表按该值筛选；不把此操作改写成自动断言通过。
- 保留[更新来源断言前的结果](smoke-before-assertion-update.json)：PID 35278，45/47，额外失败来自旧 M5「发现不接收」假设，更新为 S7 语义后通过。
- PID 35278 的设置页中点击 Toggle 行右侧空白区域，AX 值由 `1 / 已开启` 变为 `0 / 已关闭`，再点开关恢复。AXID 为 `sonori.autoReceive.toggle`。原生 checkbox + SonoriRow，regular、32pt 行高、Theme.Motion.normal；Reduce Motion 返回 nil 动画。
- 全程使用临时 fixture 来源、内存凭据；未读真实会话、未调用真实服务。完整 VoiceOver、系统大字体与人耳听感验收仍留 #9。

## 截图

原生截图来自本轮隔离实例（PID 35278）；随后只改了来源冒烟断言，产品界面未变。

![平台详情默认开启](settings.png)

![阵容新会话标记](lineup.png)

四种组件截图由同一个 AutoReceiveToggle 在 NSHostingView 中渲染，分别显示开启、关闭和禁用状态。增强对比度使用 NSAppearance.accessibilityHighContrastAqua；大字号使用 dynamicTypeSize.accessibility3，实际响应由 macOS 决定，不代替系统辅助设置验收。重放脚本：[render-previews.swift](render-previews.swift)。

| 浅色 | 深色 |
|---|---|
| ![浅色](toggle-light.png) | ![深色](toggle-dark.png) |

| 增强对比度 | 大字号环境 |
|---|---|
| ![增强对比度](toggle-contrast.png) | ![大字号环境](toggle-large.png) |
