# S11 会话标题清理验证（2026-10-13）

范围：将 S10 的 `CodexSessionName` 提升为 `SonoriCore.SessionTitle`，Codex 来源显示名及三个会话平台的展示推导共用清理规则。保留用户请求包裹内文本，跳过已知系统前导，去掉开头斜杠命令；空值使用项目／工作区回退。身份、原始需求、接收、播放和存储格式不变。

本轮最终代码验证：
- `swift build`：通过。
- `swift test`：通过，XCTest 161 项（8 项既有 opt-in 测试跳过）、Swift Testing 46 项，0 失败；跳过不算通过。
- `bash scripts/check-design.sh`、`git diff --check`：通过。
- 新增 3 个测试：包裹／前导／命令清理；空值和截断前导回退；Codex、Cursor、Antigravity 的显示名与需求回退路径。原有 Codex 回归继续检查报告正文及需求原文不变。

示例：`<USER_REQUEST>/plan 修复搜索</USER_REQUEST>` 在三个平台显示为「修复搜索」；Cursor 的 `<user_query>` 同样取内容；只有系统前导或 `/plan` 时显示「项目 · 会话」，已有 Cursor 工作区则显示「demo-workspace · 会话」。正文中的 `/plan`、未知标签和 `/fixture/project` 路径保留。

截图说明：本轮不改视图、字体、布局或 AX 元素，未新增截图、未运行 GUI 冒烟；以 fixture 展示路径断言记录文字结果。未读取真实来源或凭据，未执行安装；本轮不构成视觉、VoiceOver、真实来源或听感验收，#9 保持开放。
