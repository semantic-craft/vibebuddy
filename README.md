# Sonori

**Sonori Agent Voice** — Voices for Your Agents.

为不同智能体指定声音，接收并播报回报。独立于 VibeBuddy，保留来源许可。

- [安装、升级与卸载](docs/INSTALL.md)
- [进度与交接](docs/HANDOFF.md)
- [开发与代理约定](AGENTS.md)
- [现行决策](docs/DECISIONS.md)
- [设计规范](docs/DESIGN-SPEC.md)

Sonori 常驻 macOS 菜单栏：面板提供播报状态、暂停／继续、跳过、勿扰与待播放数量；「阵容…」（⌘L）打开平台／说话者列表，在右侧检查器配置声音。「我的分组」用于跨平台整理；菜单栏面板列出最近几条回报，可重播或复制原文。「设置…」（⌘,）提供通用、声音服务商、摘要与来源配置。关闭全部窗口后仍留在菜单栏；打开阵容或设置时临时显示 Dock 图标。顶部胶囊浮层可在通用设置关闭。

**系统要求：macOS 14（Sonoma）或更高版本。** 不需要任何 API Key 也能出声：首次引导默认使用系统自带声音；Edge TTS 无需密钥；失败默认不换声，只有显式允许备用声音时才尝试系统声音。自己的声音或摘要服务密钥在「设置」里填写，存进本机钥匙串。

当前进度与剩余工作只在 [HANDOFF](docs/HANDOFF.md) 维护；验收证据写在各 PR 正文里。

```sh
bash scripts/build-app.sh
python3 scripts/app-lifecycle.py run --preview lineup
```

Claude Code、Codex、Antigravity、Grok Build 和 ZCode 在「设置 › 平台」里一键安装钩子（分别写 `~/.claude/settings.json`、`~/.codex/hooks.json`、`~/.gemini/config/hooks.json`、`~/.grok/hooks/sonori.json` 与 `~/.zcode/cli/config.json`，先备份、只增删 Sonori 自己的条目）。DeepSeek Harness 无需插件，开启后只读增量监听 `~/.dsh/sessions`：接收新回合的开始和完成正文，不修改会话文件、不保存正文副本、不补播历史。Claude Code、Codex、Grok Build、ZCode 的钩子自带正文；Antigravity（桌面 App 2.6.0 起、IDE、agy 共用）的 `PreInvocation`／`Stop` 钩子不带正文，每次收到钩子按路径读一次该轮记录；中途停止、出错或达到上限的一轮不播完成。Codex 默认开启，其余平台需启用；关闭平台即不接收。新回报遵循自动播报与勿扰设置；菜单栏面板里选中回报可重播。来源按稳定身份管理，昵称不是身份。

Grok Bot（桌面聊天 App）没有本机 Hook：在「设置 › 平台」开启后，Sonori 用 FSEvents 监视它的客户端缓存目录，只读 Bot 名册和私聊记录，开启之后的新消息才播；每个 Bot 是一位说话者，可各配声音；群聊不播，不读登录信息，回复只在内存。

Herdr（终端里跑多个智能体的工作区）只报告智能体状态：在「设置 › 平台」开启后，Sonori 连接 Herdr 的本机 socket，智能体开始、完成和等你确认时各播一句固定短句，不读窗格内容；每个智能体在每个项目是一位说话者。已由 Sonori 原生接入的六个智能体平台在 Herdr 里不重复播。

Grok Build 按官方 [Hooks](https://docs.x.ai/build/features/hooks) 接入：安装后重开会话，可用 `grok inspect` 或 `/hooks` 确认。自定义 `GROK_HOME` 时，给 Sonori 进程传入同一绝对路径，或运行 `python3 scripts/sonori-hooks.py install --agents grok-build --grok-home /absolute/path`。Grok 同时加载 Claude 的 Hook 时仍归入 Grok，重复事件只播一次。`Stop` 是上游的停止检查点；若另一条 Hook 要求继续，本轮随后变更的回复仍会作为新回报。

ZCode（[zai-org/ZCode](https://github.com/zai-org/ZCode)，CLI 与桌面 App 共用 `~/.zcode/cli/config.json`）按其原生 Hook 接入：安装写入 `hooks.events` 的 `UserPromptSubmit` 与 `Stop` 并打开 `hooks.enabled`（已显式关闭时不改动、提示先自行打开）。`Stop` 带完整最终回复与 `turnId`，同一回合重投只播一次；其他钩子要求继续的检查点（`stop_hook_active`）不播，子代理与工作流子会话不播。

说话者与设置保存在 `~/Library/Application Support/Sonori/state.json`；回报只在内存中，不留历史（每个会话保留最新 2 条、最多 15 个会话，待播和置顶的不裁）。0.7 的 `inbox.sqlite` 首次启动时只导入说话者与设置，原文件改名为 `.migrated-<时间>` 备份、不删除；旧版的文件来源连接和已下线平台（Cursor、旧版 Grok Bot 缓存来源、OpenCode）的说话者不导入。偏好 bundle ID 为 `com.sonori.agentvoice`；Hook 接收仅监听本机端口，不提供自动更新源；安装后可在通用设置显式启用独立登录项；可选文本服务凭据独立存于 `com.sonori.agentvoice.text-service` 钥匙串，声音服务商凭据分别存于 `com.sonori.agentvoice.voice.<provider>`。重启不保留队列和回报。全文最多朗读 11800 字符，超长明确失败且保留原文。默认失败不换声；只有显式允许备用声音时才尝试同语言 Edge／系统声音，菜单栏面板显示实际声音与备用原因。

构建脚本生成本机架构的 ad-hoc 签名 App；不是 Developer ID 签名、公证或公开发行。运行产物不需要 Swift、Python、源码 checkout 或个人 API Key。

```sh
swift build
swift test
```

构建和默认测试不加载凭据、不调用真实供应商、不启动 VibeBuddy。语音 API 的可用性需另行真实验收。

「设置 › 人设」选全局人设，阵容侧栏可给某个说话者单独选。人设是 `~/Library/Application Support/Sonori/personalities/` 里的 Markdown 文件（首次启动从内置的 严肃播报／清甜／微醺／撒娇少女／火辣少妇 复制出来，可改可加）：元数据写语速、音高和各服务商的配套音色，「## 声线」是给语音服务商的发音指令，「## 口吻」是改写摘要的语气要求，「## 示例」是试听句。人设只改语气、声线和配套音色，不增删事实；系统声音和不支持指令的服务商只改摘要口吻。

在「设置 › 摘要」选择兼容服务完整 HTTPS 地址、模型并通过安全输入框保存专用 API Key；默认未配置、不会发送正文。每个 agent 的「声音设置」可选全文／摘要和原语言／跟随音色／中文／英文／日文／韩语。处理在播放时发生，入队保存当时配置；原语言摘要失败回退原文并注明，翻译失败停止该条，语言与音色不兼容不换声。待播文本和回报只在本次进程内保留，重启清空。实际验收与已知限制见 [HANDOFF](docs/HANDOFF.md)。

发布记录保存在 [GitHub Releases](https://github.com/semantic-craft/sonori/releases)。仓库保留现行源码、回归测试和维护文档；`.build`、`dist`、`.scratch` 均为可清理的本地产物。
