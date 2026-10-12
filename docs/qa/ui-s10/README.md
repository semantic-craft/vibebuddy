# S10 显示名与相对时间

2026-10-13，独立 clone `ui-s10`，分支 `codex/ui-s10-20261012`。基线 UI-PLAN 尚无 S10 行，本轮按用户明确要求补入。仅修两项展示逻辑。

## 改动

- Codex 优先沿用有效来源／自定义名称；从既有 rollout 读取可用 `name`／`title`，否则提取首条真实用户消息。支持 `event_msg.user_message` 和 `response_item` 文本块，跳过 AGENTS 指令、环境及权限／协作前导；同一消息先剥离前导，再取请求。无标题时按 `cwd` 的项目名回退「项目名 · 会话」，项目也缺失则显示「项目 · 会话」。不调用 thread/list，不增加来源读取路径。
- 展示元数据走已有 batch.displayName；已接入的旧档案通过 AppModel 内存映射展示，保留已存名称、自定义名、稳定身份、报告需求上下文及存储格式。不改变完成判定、接收或播放逻辑。
- 相对时间负差值钳为 0，未来时间及 0–5 秒显示「刚刚」。菜单栏、阵容、历史列表与平台状态共用 RelativeTimeLabel；历史详情仍保留绝对时间。保持 Theme.Font.meta 与既有 AXID 派生规则，无新增尺寸、颜色或控件。

## 验证摘要

- `swift build`、`swift test`、`bash scripts/check-design.sh`、`bash scripts/build-app.sh` 通过。
- XCTest：Core 65、App 93，共 158 项，8 项既有跳过，0 失败；Swift Testing 46 项通过。新增 4 项最小回归，并在既有来源监控测试补断言：前导超过 2000 字、混合消息、标题优先、缺省名、旧名称恢复及时间边界。所有会话均为合成 fixture。
- 隔离运行 `--ui-smoke-test --lineup-preview`，PID 57892：46 passed、1 failed、0 skipped。失败为 `searchShortcutFocusesText`，与 S9 记录一致，未修改或放宽 ShellSmokeAcceptance。通过数不代表全量原生验收通过。
- 手动打开历史弹出层，AX 中各行时间为中文相对时间，与阵容一致。仅使用临时收件箱、示例来源和内存凭据；未安装 App。

## 截图与边界

[阵容](lineup.png)、[历史](history.png)均为本轮隔离实例实际截图。历史截图显示时间组件接入；名称清理与未来时间／5 秒边界以 fixture 测试为证，不把普通示例名称截图当作来源验证。未改共享组件外观，未重新生成四种组件 Preview；系统深色、增强对比度、大字号、VoiceOver 全流程及真实来源仍待用户验收，见 #9。

遵循 xw-design 和 DESIGN-SPEC 的现有原生布局、语义色与尺寸，不引入新交互；本轮已读取 Apple 官方 DocC 原文：[菜单栏](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar)、[Settings](https://developer.apple.com/design/human-interface-guidelines/settings)、[Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars)、[Layout](https://developer.apple.com/design/human-interface-guidelines/layout)、[Writing](https://developer.apple.com/design/human-interface-guidelines/writing)、[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility)。本文件仅保存摘要与截图，不提交完整日志。
