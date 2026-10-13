# SONORI-LITE-1 · 2026-10-14

本轮从 `d2e90d1` 开始，在 Codex 已分配的独立 worktree、分支 `codex/sonori-lite-1` 实现。实际权限为 `danger-full-access` / `approval_policy=never`。授权终点是提交、推送和 PR；不合并、不安装到 Applications、不读取真实来源或凭据。

## 行为与取舍

- 非置顶回报保留最近 30 天内最新 2000 条，任一上限先触发即清理；时间按 `receivedAt`，已有历史导入在启动时沿用来源时间折叠。零时间戳异常记录一并清理。置顶沿用现有说话者星标，平台说话者置顶保护其所有会话回报；置顶回报不占 2000 条额度，没有新增单条回报置顶功能。
- 启动、接收/状态变更、每分钟维护均执行保留策略。过期回报的待播项一起移除，防止悬空引用；无人引用的连接仅在旧格式无创建时间或创建超过 30 天时移除。新建连接不会因说话者尚未接入而被误删。来源文件不动。
- 磁盘格式为 v4 manifest（沿用 `inbox-v1.json` 路径）+ 内容寻址的 `.bodies-<sha256>.json`。正文和原始需求单独保存；已读、播放、摘要结果、队列和设置在 manifest。先原子写正文，后原子替换 manifest，再清理旧正文代际。v1–v3 自动迁移，回归核对正文、需求、摘要、已读、音色、队列和设置；缺失或损坏正文时启动失败并保留文件，不空白覆盖。
- 原有 2 秒合并写入和退出 flush 保留。状态变更不重写正文；新增/裁剪正文仍写一个正文快照。并非数据库，也没有后台写盘线程；不宣称消除了所有主线程编码成本。**旧版本不能读取 v4，回退需恢复升级前数据副本；按政策裁掉的记录不会由本 App 恢复。**
- Codex、Cursor、Grok Build、Antigravity JSONL 首次读取最多末尾 128 KiB；切掉开头不完整行，避免将半个 UTF-8 字符或 JSON 解码为回报。后续读取保留 128 KiB 重叠并读完新增字节，避免突发追加超过窗口时漏掉中间完成事件；单次增量超过原有 64 MiB 上限明确报错。进程内游标缓存最多 1024 个文件，文件替换/缩小重新建立尾部基线。
- Codex 身份校验单独读取最多 64 KiB 文件头；既有的只读显示标题路径从 512 KiB 降为 128 KiB。这里的 128 KiB 指会话历史尾部，不把必需身份头读声称为零成本。文件头之外的首次用户需求不可用时不伪装成尾部最近一条用户消息；已知标题不被缺失值覆盖。
- Cursor/Grok Build 用消息的绝对字节位置 + 正文摘要保持 ID 稳定。首次静默基线为旧行数 ID 建立去重别名；后续不同位置的同文回报仍能进入。Cursor 缺失时间戳时读文件创建时间，已有零时间戳记录按清理政策处理。JSON 数组缓存（Grok Bot）、SQLite 状态和独立 Yobiru receipt 保持各自原有读取契约，不拿 JSONL 尾切应用到它们。
- 菜单栏用 17pt 单色 template 猫头，右上 6pt 点：勿扰优先、其次正在朗读、其次未读；闲置无点。Sonori 无独立待办实体，右侧数字对应未读回报数量；辅助功能同时读出状态和数量。App 图标为石板蓝底白猫，代码生成，几何来自 VibeBuddy 的 MIT `BuddyCat`，来源哈希在 `docs/port-manifest.json`。

## 可重复 fixture 对比

运行：`swift test --filter LiteStorageTests`。测试仅使用随机系统临时目录，完成后删除；正文为重复的 `fixture report`。基线 writer 复现改动前的 sorted-key 整份 JSON 原子写入算法，**不是对真实用户收件箱或旧版 App 进程的测量**。

2400 条记录、每条约 2250 字节合成正文、时间间隔 1500 秒；清理后保留 1729 条。

| 指标 | 旧整份快照算法 | 本轮实现 |
|---|---:|---:|
| 收件箱总字节 | 6,048,650 | 4,459,842 |
| 高频状态文件字节 | 6,048,650 | 466,971 |
| 正文字节（独立文件） | 已包含在快照 | 3,992,871 |
| 20 次同步已读更新：原子写入次数 | 20 | 20（仅 manifest） |
| 20 次同步已读更新：大正文重写次数 | 20 | 0 |
| 20 次同步已读更新：写入字节 | 120,972,790 | 9,339,210 |
| 启用既有 2 秒合并后的 20 次突发更新 | 原有机制同样可合并 | 1 次 manifest、0 次正文 |

组合效果：总大小减少约 26.3%，该 fixture 的 20 次更新写入量减少约 92.3%。这里同时包含保留策略和拆分效果；不把总写入次数 20→20 写成下降。CPU、RSS/峰值内存和真实长期运行负载没有同条件实测，**未验证**。

## 实际验证

- `swift build`：通过；有原有 `TextServiceEditor.swift:106` trailing-closure warning。
- 完整测试摘要见 [test-results.txt](test-results.txt)。
- `swift test`：268 项，260 通过、8 跳过、0 失败。XCTest Core 97（跳过 3）、App 113（跳过 5）；Swift Testing Audio 55 + App 3。新增存储 6 项、尾读 5 项、猫头/状态优先级 1 项。最后的 Codex 身份头实时校验调整另跑 `TranscriptTailTests`。
- `bash scripts/build-app.sh`：release 构建、ad-hoc 签名及严格验签通过。首次注册清理提示 `lsregister -u` 返回 `-10814`；隔离运行退出后同一工作区的清理命令成功。没有复制安装包。
- `open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview`：PID 29811，48 项中 47 通过、1 失败、0 跳过。`searchShortcutFocusesText` 未通过；该项在既有 UI QA 中已有记录，本轮没有更改搜索框。原始结果见 [smoke-29811.json](smoke-29811.json)。完成最终增量读取调整后重新打包，PID 49899 复验同为 47 通过、1 失败；见 [最终 smoke-49899.json](smoke-49899.json)。CUA 实际看到隔离阵容及示例回报；退出后核对进程不存在。菜单栏猫头的 light/dark 点色、完整 VoiceOver 与用户听感尚未人工验收。
- `bash scripts/check-design.sh`：失败，唯一命中为未改动的 `OnboardingView.swift:114` 的 `frame(width: 110)`；本轮菜单栏使用 Theme token，未扩大范围修首次引导。
- `git diff --check`：通过。
- 缺少正文文件、写 manifest 失败后的旧代际恢复、旧格式迁移、置顶与 30 天/2000 条、零日期及孤立连接、跨 UTF-8/JSON 边界、增量超过 128 KiB、游标移动后的稳定 ID 均有 fixture 回归。

首轮测试中的旧顶层 JSON 假设已改为经 `InboxStore` 重启读取后比对，不削弱无损检查。初版误删新连接由创建时间边界修正。Grok Build 遇到新一轮半行追加时改为不重新报告上一轮完成。

未做：真实数据迁移验收、外部语音/摘要调用、CPU/内存同条件对比、手机版、额外摘要功能、安装、合并、发布。AGENTS.md 保持原样。


## PR #82 追加修复与复验（2026-10-14）

- 状态点明确使用橙色（勿扰）、蓝色（朗读）、紫色（未读），不跟随可能为绿色的系统 accent。猫头仍为 17pt `NSImage.isTemplate`，App 图标仍为石板蓝底白猫；本轮查看了实际 PNG。
- `OnboardingView` 的 110pt 来源标签宽度移入 `Theme.Size.onboardingSourceLabel`。`scripts/check-design.sh` 原样保留，现在通过。
- 搜索诊断先复现 47/48，逐项试验排除仅切换 main window、重开 SwiftUI 场景、仅替换输入框、仅调用菜单路径的方案。观察到切窗后搜索菜单未执行；直接送到原搜索动作后，原 SwiftUI 工具栏输入框仍未获得文本焦点。最终用阵容窗口范围内的精确 ⌘F 处理器调用同一搜索动作，工具栏换成原生 `NSSearchField`。设置窗口、其他修饰键、附着 sheet 与卸载后的视图不接管此快捷键；声音侧栏继续聚焦原有音色搜索。
- 原有 smoke 的 `NSTextView` 第一响应者判定保留，没有删除、改名或豁免搜索检查。事件观察器调整到窗口处理器之后注册，使应用消费键盘事件后仍能识别投递，避免焦点失败变成“未投递”跳过。
- PID 44788：[48/48 全通过、0 跳过](smoke-44788.json)，搜索第一响应者为 `NSTextView`。随后 CUA 实际操作验证：⌘F 输入 `zz-no-match` 后列表为 0，点击原生清空按钮后恢复 1 位 fixture 说话者；离开输入框后再次 ⌘F 聚焦；打开声音侧栏后 ⌘F 聚焦“搜索音色”。
- 完整 `swift test`：269 项，261 通过、8 跳过、0 失败；新增窗口范围与修饰键回归。详见 [测试摘要](test-results.txt)。
- **真实收件箱副本迁移及 main/PR 各 5 分钟 CPU/RSS 对比仍待用户确认授权；本轮没有读取真实收件箱，不能从 fixture 写入字节推出真实 CPU/内存改善。**

- 最终打包后 PID 56340 再次 [48/48 全通过、0 跳过](smoke-56340.json)，包含补强后的事件观察器与 sheet 防护。release 构建/ad-hoc 签名/严格验签通过；隔离实例已退出。构建收尾曾提示 `lsregister -10814`，退出后定向注册清理成功。

### 实际系统深浅色下的状态栏视图

在最终隔离进程 PID 56340 中，先以系统 Light 运行，再通过系统设置切到 Dark，分别捕获真实 `NSStatusBarWindow.contentView`；随后已恢复原 Light 设置。只保存 Sonori 自身的 106×66 原生视图，无桌面或其他 App 信息，没有合成/重绘猫头。它们是实际状态栏视图快照，**不是整个桌面的截图**；当前 CUA 截图只返回 App 窗口，无法取得完整菜单栏截图。

| 系统 Light | 系统 Dark |
|---|---|
| ![Light 系统下的原生状态栏](menu-system-light.png) | ![Dark 系统下的原生状态栏](menu-system-dark.png) |

两张实际快照相同：当前菜单栏在两种系统外观下均呈白猫和白色未读数字。系统外观切换不保证菜单栏自身变浅；不能把这些图片说成“浅底黑猫”的验证。图片能验证猫头/数字及无绿色像素，**未单独证明三种状态点颜色均可见**；代码明确使用橙/蓝/紫，状态点的逐态视觉验收仍保留此边界。App 图标见 [128pt 原始 PNG](../../../Resources/AppIcon.iconset/icon_128x128.png)。

复现原生视图捕获：使用 `open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview --menu-bar-capture`，待该 PID 的 smoke JSON 写出后，在 180 秒窗口内通过系统设置切换外观；PNG 位于同一系统临时目录，文件名为 `sonori-menu-<PID>-light.png` / `dark.png`。捕获不改变外观，系统切换需操作者完成并恢复。
