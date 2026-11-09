# Sonori 代理指南

- **PStack 自动接力约定（A → B → C 跨对话推进）**：全景切片队列在 [docs/pstack-relay.md](docs/pstack-relay.md)，决策账本在 `.scratch/pstack-relay/decisions.tsv`。每次对话完成一个切片并通过验证后，必须运行 `scripts/pstack-relay advance <SLICE_ID> --evidence "<sha/receipt>" --copy`（若仅查询状态则运行 `scripts/pstack-relay status --copy`），并在回复末尾附上生成的 `## Next Chat Prompt (Copy & Paste)` 代码块，供用户直接粘贴到下一个新对话。

Sonori 是常驻 macOS 菜单栏、为不同智能体配置声音并接收和播报回报的独立应用。

规划里程碑或判断功能是否已合并／待验收时读 [唯一进度与交接入口](docs/HANDOFF.md)；[现行决策](docs/DECISIONS.md) 按主题列出当前约束。局部修复与文档修改按需查阅即可。PR 改变里程碑进度时更新 HANDOFF；做出新的产品或架构取舍时更新 DECISIONS 对应主题，并删除被替代的约束。

开发进度在 `progress/`（progress.json + 生成的自包含 index.html），更新时按 progress-page 技能 `python3 progress/progress.py refresh|render|check`，生成物不手改。

## 目录与界面地图

| 路径 | 职责 |
|---|---|
| `crates/sonori-contract/` | 跨模块代数类型、不变量与无障碍契约 |
| `crates/sonori-domain/` | 纯内存收件箱、说话者/音色继承与播报规则状态机 |
| `crates/sonori-macos-sys/` | AppKit／Security／语音识别等系统能力桥（钥匙串队列、NLLanguageRecognizer 等），不含交互 UI |
| `crates/sonori-ingest/` | 受支持智能体平台解码器、本机 `/hook` HTTP 接收与 Hook 安装器 |
| `crates/sonori-audio/` | 语音供应商协议、摘要一次重写管道与连续 PCM 播放引擎 |
| `crates/sonori-host-api/` | 版本化 C ABI（`include/sonori_client.h`）：只读投影快照与 `UserIntent` 入口 |
| `crates/sonori-app/` | 纯 Rust 主程序入口、CLI 生命周期与隔离 smoke 探针 |
| `platforms/macos/` | 原生宿主：AppKit 菜单栏／胶囊／Dock；SwiftUI 阵容墙、声音抽屉、设置与首次引导 |
| `Tests/golden/` | 8 份跨模块黄金测试向量集（265 条向量） |
| `docs/` | 现行设计规格、安装说明、决策与交接 |
| `scripts/` | 本地 App 打包、隔离验收与 hook 脚本 |

界面修改按入口定位：`crates/sonori-app` 定义启动与生命周期；`crates/sonori-host-api` 提供宿主可读快照与意图；`platforms/macos/Sources/SonoriMacOS` 管理菜单栏、胶囊、阵容墙、`LineupVoiceDrawer`、设置与首次引导；`crates/sonori-audio` 管理播放队列与合成状态。不要再向已删除的 `crates/sonori-ui`（GPUI）或 WebView 胶水找入口。

## 构建与验证

在当前工作区根目录、非 login shell 中执行，不加载开发凭据：

```sh
scripts/check              # check-rust-migration.py（cargo test + 黄金向量棘轮）与离线脚本回归；全局 `check` 会找到它
bash scripts/build-app.sh
```

需要已有 macOS 14+ 与 Rust 工具链（`cargo`）。打包产物为当前工作区 `dist/Sonori.app`，使用 ad-hoc 签名，不是公证发行版；不复制到 Applications。

更新本机日常 App 时，用 `SONORI_SIGN_IDENTITY=auto bash scripts/build-app.sh` 构建，再走 `scripts/app-lifecycle.py install`。安装入口会拒绝 ad hoc 签名的包，否则每次安装都会让用户输入钥匙串密码（LESSONS，3 次）。`--apply` 装好后由它按登录启动的环境启动 App 并按变量名核对；不换构建只重启时，先退出 App 再运行 `app-lifecycle.py start`。不要从自己的 shell `open` 日常 App，会话令牌和开发凭据会跟进去（LESSONS，2 次）。

界面验收使用隔离实例：

```sh
python3 scripts/app-lifecycle.py run --preview lineup
```

统一入口会在临时副本设置 Sonori QA 名称和固定标识 `com.sonori.agentvoice.qa`（电脑操作授权跨重启保留），同一时间只允许一个 QA 实例，第二个会被锁拒绝；并强制两项参数一起使用：`--ui-smoke-test` 使用进程独立临时收件箱、关闭来源监控并注入内存语音凭据；`--lineup-preview` 加入示例阵容并保留窗口供人工检查。不要单独用预览参数代替隔离参数。隔离进程默认 30 分钟后自己退出（`--minutes` 可调），启动它的进程消失时也会随之退出，Dock 与菜单栏标「QA」；退出会清理本轮临时收件箱和偏好；硬中断遗留由下一次隔离启动按标记和独占锁回收。显式 `--data-directory` 和原生 smoke 报告保留。

首次引导验收使用 `python3 scripts/app-lifecycle.py run --preview onboarding`：使用临时来源目录与示例数据，关闭真实来源监控，凭据与登录项使用内存替身；示例接入不代表真实用户验收。

原生检查写入系统临时目录的 `sonori-m1-smoke-<PID>.json`；核对 `processID` 和 `checks`。结果为 `passed`、`failed`、`skipped`，跳过原因在 `skipReasons`；跳过不算通过。隔离模式使用进程专属 UserDefaults、内存凭据与临时收件箱，不保存真实服务配置。自动化检查通过不代表视觉、鼠标操作或人耳听感通过。

默认测试使用 stub、fixture 和内存凭据；文档修改检查差异、链接与约束即可，不为此构建 App。真实服务验收写在 对应 PR 正文里，不得把历史验收结果当作新提交的验证证据。

## 参考代码检索（XERJ）

写语音服务商、来源适配、菜单栏／登录项或配额读取前，先查同类开源项目怎么做，再动手。本机 XERJ 节点（`http://127.0.0.1:9200`）上有两组索引：

| 前缀 | 内容 |
|---|---|
| `sonori` | 本仓库源码、文档与测试 |
| `sonoriref` | 固定提交的参考仓库：`edge-tts`（Edge 朗读协议、Sec-MS-GEC）、`CodexBar`（Swift 菜单栏、读 Codex／Claude 用量）、`ccusage`（Claude Code／Codex 会话日志解析）、`MenuBarExtraAccess`、`LaunchAtLogin-Modern`、`claude-code-hooks-mastery`（Hook 事件与朗读）、`codex`（仅协议与 rollout 目录） |

```sh
xerj search --prefix sonoriref-edge-tts "sec-ms-gec clock skew"   # 限定单个参考仓库，按描述找实现
xerj def --prefix sonoriref "DRM"                                  # 已知名字，跨全部参考仓库查定义
xerj def --prefix sonori "InboxRetention"                          # 本仓库内查定义
```

- 单仓前缀为 `sonoriref-<仓库名小写>`。`CodexBar` 体量占参考索引大半，宽泛查询用 `sonoriref` 时它会淹没小仓库，先限定单仓。
- 结果引用为 `仓库/路径:行号` 再写代码；检索不到就直说，回到常规阅读，不凭记忆补。熟悉的系统 API 不必检索。
- 借鉴机制可以，复制代码先看许可：本仓库 MIT；`edge-tts` 主体为 LGPL-3.0、`claude-code-hooks-mastery` 无许可文件，两者只读不抄；`codex` 为 Apache-2.0，其余 MIT，复制时保留版权声明。
- `bash scripts/xerj-refs.sh` 按固定提交同步克隆（`~/.cache/xerj-ref/sonori`）并增量重建索引；改参考仓库只改脚本里的清单。脚本不安装 xerj、不启动节点，缺少时报告阻塞。
- 已知限制：节点为默认词法嵌入，换个说法、无共享词时搜不到；Swift 定义提取会漏部分顶层类型（如 `ChunkedSpeechSynthesizer`），`def` 无结果时改用 `search`。

## 界面约定

实现或审阅界面前读 [现行设计规范](docs/DESIGN-SPEC.md)，结合 [Apple HIG](https://developer.apple.com/design/human-interface-guidelines/) 检查以下事项；当前进度以 HANDOFF 和代码为准。

- 菜单栏附加项：关窗不退出，三态含义清晰；打开阵容／设置时显示 Dock 图标，全部关窗后恢复菜单栏常驻。
- 设置窗口：复用独立窗口，配置按通用、服务商、摘要、来源组织；未实现项不得伪装成可用功能。
- 无障碍：图标和状态有可读标签，不只靠颜色传意；检查键盘焦点、可读性及辅助功能访问。
- 快捷键：阵容 ⌘L、设置 ⌘,；检查菜单注册与实际开窗行为。顶部胶囊不抢焦点。
- 状态判断使用模型中的类型、枚举与稳定身份；不得解析界面文案（如“已连接”前缀）来驱动业务或判断连接／播放状态。昵称不作身份键。

## 分支、PR 与禁区

- 一个里程碑一个 PR；正文写 `Closes #n` 关联其实际完成的 issue。没有对应 issue 的独立文档 PR 说明来源，不虚构编号或关闭仍进行中的里程碑。
- 只经分支与 PR 交付，只用 squash 合并；绝不推送 main，禁止 force push。复核过差异、构建与测试（文档 PR 查差异与链接）通过后，代理自行 squash 合并，包括自己开的 PR，不再等用户点合并（2026-10-19 用户要求）。
- 在指定的工作目录里工作（需要隔离时使用 `~/Projects/.worktrees/sonori/<任务名>` 下的 Git worktree）；保留已有改动，不进入其他正在开发的工作目录改文件。
- 不读取、写入或试用真实凭据，不借用其他 App 的钥匙串；用 fixture 和内存凭据验证。
- 代理不得读取或改动真实 `~/.codex`、`~/.claude` 数据与配置；Hook 开发使用仓库 fixture 和隔离实例的临时 home。产品经用户授权写入 hook 文件的能力不等于代理验收授权。
- 不安装任何软件、依赖、系统声音或 App；所需工具缺失时报告具体阻塞。

## 工作节奏（2026-10-19 用户要求，硬规则）

- 同时最多 2 个开放 PR。开新 PR 前，先让旧的合并或关闭；草稿 2 天没有进展就关闭，或请用户决定。
- 一个 PR 只装一组能一起验收的改动；代码差异（不含测试）尽量不超过 800 行。结果没把握的性能／内存实验单独开 PR，不和已确认的修复捆在一起。
- 验收证据写进 PR 正文：跑了什么命令、结果、哪些没覆盖。不向仓库提交截图、AX 树、日志、JSON 报告或二进制哈希清单；确需保存的附在 PR 评论里。
- 不跑一小时以上的常驻、压测或多轮复验，除非用户明确要求。
- HANDOFF 控制在 80 行内，只写当前状态、开放工单、已知限制和下一步；已合并工作的细节留在 PR，不在 HANDOFF 里罗列提交哈希。
- 不为复盘、补记教训单独开 PR；教训随相关的修复 PR 一起提交。
- 交给用户的手动验收只在 HANDOFF「用户验收清单」一处维护，每项必须写明防什么、已有证据、为什么必须人做、约几分钟。已有证据覆盖大部分风险、剩余差别小的项写进「已知限制」，不让用户做；不要从 issue、矩阵或旧清单直接照抄验收项（2026-10-16、10-18、10-19 三次出现，自 LESSONS 升级）。

## 仓库整洁（2026-10-19 用户要求，硬规则）

- 仓库只放产品现行需要的代码和文档。原型、截图、渲染图、临时测试、调研草稿、验收日志这类一次性产物放 scratchpad 或系统临时目录，用完删除；有价值的结论写进代码、DECISIONS 或 PR 正文，产物本身不入库。
- 不留历史文档：做完的票据、验收矩阵、调研报告、移植记录不进仓库，也不建归档 tag 或 `archive/*` 分支；证据只写在 PR。
- PR 合并后删除本地和远程分支；本任务的临时 worktree 或克隆在任务交付后立即移除，不长期保留。

## 验收记录与错题本（硬规则）

- PR 正文（或交付评论）写清三项：①回退测试：哪条回归测试先失败、修后通过；没有就说明为什么。②真实使用情况：在真机、真实数据或真实界面上实际跑了什么、结果如何；没跑就写「未在真实环境验证」。③没跑到的项目：跳过的检查、没覆盖的场景和原因。只写「测试通过」不算验收，旧记录不能充当这次的证据。
- 实现、评审或验收前读 [LESSONS.md](LESSONS.md) 中与本次改动相关的条目。返工、用户纠正、验收漏项按其中的四行格式记录；同一条教训在 3 个不同日子出现，就升为本文件的硬规则，并在 LESSONS.md 里注明去向。

## 测试硬规则（2026-10-16 按用户要求去掉无收益测试）

- 只写改动前会失败、能拦住真实回归的行为测试；PR 里说明它在改动前怎样失败。
- 不加凑数、重复已有覆盖、或只测实现细节（内部常量、调用次数、复杂度、源码字符串）的测试；不加与风险不相称的性能基准、长时间压测或多轮循环。
- `## 本机待办` 和 `## 需要真机` 只列这次改动真正碰到、而 CI/已列的门禁覆盖不到的内容；一个命令已包含另一个时只列外层那一个。
- 花钱或丢数据的路径、只能在真机上验的项、安全扫描照常保留。

## Agent skills

### Issue tracker

工单在 GitHub Issues（`semantic-craft/sonori`），用 `gh` 操作。见 `docs/agents/issue-tracker.md`。

### Triage labels

沿用默认五个标签（`needs-triage`、`needs-info`、`ready-for-agent`、`ready-for-human`、`wontfix`），仓库已建好。见 `docs/agents/triage-labels.md`。

### Domain docs

单上下文：根目录 `GLOSSARY.md`，决策记录在 `docs/DECISIONS.md`。见 `docs/agents/domain.md`。
