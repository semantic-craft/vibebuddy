# S2 平台与显示名验证（2026-10-12）

范围：[UI-PLAN S2](../../UI-PLAN.md)。进度只见 [HANDOFF](../../HANDOFF.md)。

- App 层 `PlatformInfo` 注册已有五个平台，14pt SF Symbol + 语义颜色 + 平台辅助功能标签；卡片、声音检查器与阵容搜索共用显示名。
- 优先既有显示名（含用户昵称、Grok bot 名），旧自动占位名称不当成来源名称；会话使用已保存的首条需求上下文前 24 个字符，Cursor 带 scope 中已有的工作区。Codex/Antigravity 没有独立项目或标题字段，故只显示可得标题；没有上下文回退 `#短 id`，不从正文猜测、不读取来源文件。
- 在完整阵容中判重，附账号／工作区；同范围重名再附平台与可区分的短 ID。原始三元组移到 tooltip，资料编辑中放入折叠的“高级”。不改身份、存储、接收或播放行为。

## 工程验证

非 login shell 执行 `swift build`、`swift test`、`bash scripts/build-app.sh`，均通过。XCTest 共 137 项（8 项 opt-in 验收跳过，0 失败）；Swift Testing 45 项通过。新增 3 项纯展示测试覆盖名称优先级、上下文截断、短 ID 回退、同账号重名和短 ID 碰撞，以及五个平台注册与未知平台回退。

隔离命令：

```sh
open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview
```

最终打包进程 **15946**：[smoke.json](smoke.json) 47 项中 46 passed、1 skipped、0 failed。`searchShortcutFocusesText` 因宿主未授予前台或 keyWindow 跳过，不计通过；其余包括窗口复用、设置、菜单栏/Dock 生命周期。随后人工工具交互中 ⌘F 聚焦搜索、设置查询 `Antigravity` 后仅保留目标平台，名称仍附 `stub-account-3`，验证筛选不改变重名规则。未改 ShellSmokeAcceptance。

## 截图与交互

![Grok Bot 与 Codex 重名、平台徽标及声音检查器](lineup-inspector.png)

![Cursor、Antigravity CLI 与 Yobiru 平台符号](platforms.png)

截图均为本轮隔离实例；预览覆盖五个平台，冒烟另注入一个 `source-smoke` fixture，所以前后总数分别为 5 和 6。验证了检查器“完成”关闭、平台搜索、名称及 tooltip 的辅助功能树；未将 AX 检查视为完整 VoiceOver 验收。没有真实来源、凭据、收费调用或人耳听感验收；未安装 App，结束后已停止该隔离 PID。
