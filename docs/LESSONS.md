
## 验收要在用户实际打开的那份安装上做（2026-10-13）
- 用户打开的是 `~/Applications/Sonori.app`，不是仓库里的 `dist/Sonori.app`。重建后两份都要替换（先备份），确认系统里只跑一个实例，再在用户那份上截图验收。
- 窗口是「当前窗口」还是「非当前窗口」，外观会不一样（选中行颜色、工具栏底板）。两种状态都要截图看。

## 性能与播报夹具（2026-10-14）
- CPU 秒使用 `getrusage` 的 timeval；不要把 Apple Silicon 的 Mach 时间 tick 直接除以十亿。唤醒单独读取内核计数，循环数不是唤醒数。
- AppModel 自带订阅收件箱的播放器。测试注入第二个播放器时，先禁用默认播放所有者，避免重复消费队列；当前摘要流程使用 announcement `.all`，legacy `alwaysRead` 会保留旧的关闭摘要语义。

## 状态与保活边界（2026-10-14）
- Amphetamine 5.3.2 的 start 会结束既有会话，end 也影响 Trigger；没有归属 token 时，“先检查无会话”仍有竞争窗口，不能证明可安全释放。用自己持有的系统 assertion ID，不接管外部会话。
- Yobiru `wake_rate` 是每发送者/agent 每小时允许的 now 次数，不是秒数；状态面板必须对照实际实现解释字段。配置、文件存在和 UUID 形状均不证明运行健康。

## 设置标题栏衔接（2026-10-14）
- 规则：NavigationSplitView 设置窗口的接缝要核对整个原生宿主；统一工具栏配合 fullSizeContentView、透明标题栏和明确分隔线样式，保留安全区。
- 原因：只有 `.unified` 时右侧仍有独立底板与横线；只去横线仍留下侧边栏边缘台阶。
- 证据：[本轮基线与浅深色真实窗口](qa/settings-titlebar-1/README.md)，最终隔离 PID 86010 烟测 48/48。Seen **1×**：本轮独立定位到这一类布局问题；四页和多次截图不重复计数。

- **先核对已安装 CLI 主版本，再用当前原生事件验证插件；不能把旧版本的加载失败当成当前根因。** — OpenCode 已从上轮 1.18.34 变为 2.0.28，先发现 managed service 端口冲突，再确认 V1 入口不兼容；V2 完成事件闭环通过，旧版本超时仍明确未复验。 — [本轮证据](qa/mac-milestone-1/README.md)。 — Seen 1×。
- **把取消与错误分开，备用只在主服务失败后串行启动；手动重试不能命中失败缓存。** — Qwen/Gemini 路由同时约束费用、手选服务与取消语义；测试核对最大并发为 1 和重试顺序。 — SummaryRoutingTests、[QA](qa/mac-milestone-1/README.md)。 — Seen 1×。
