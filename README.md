# Sonori

**Sonori Agent Voice** — Voices for Your Agents.

为不同智能体指定声音，接收并播报回报。独立于 VibeBuddy，保留来源许可。

- [安装、升级与卸载](docs/INSTALL.md)
- [现在到哪 / 下一步](docs/STATUS.md)
- [开发与代理约定](AGENTS.md)
- [决策台账](docs/DECISIONS.md)
- [Spec](docs/planning/backlog/voice-app/PRD.md)
- [Tickets](docs/planning/backlog/README.md)
- [代码移植记录](docs/PORTING.md)
- [验证状态](docs/qa/audio-port.md)

Sonori 现在常驻 macOS 菜单栏：面板提供播报状态、暂停／继续、跳过、勿扰与最近进展；「阵容…」（⌘L）打开部门卡片墙，点卡片可在右侧选择声音、收藏或套用部门预设。「历史」标签保留收件箱、筛选、原文、摘要与重播。「设置…」（⌘,）提供通用、声音服务商、摘要与来源配置。关闭全部窗口后仍留在菜单栏；打开阵容或设置时临时显示 Dock 图标。顶部胶囊浮层可在通用设置关闭。

当前已接入系统声音和 Edge、MiniMax、Gemini、OpenAI、千问、豆包、Grok 播放，支持中文、日语、韩语、英语音色（M4 已合并；Grok 与韩语的真机人耳试听待补）。M5 已实现来源设置页、候选发现和 Cursor 只读；真实来源验收尚未完成，见 [M5 验收](docs/qa/ui-v1-m5.md)。M6 已合并：普通回报播提示音，里程碑按原文或摘要朗读；文本服务位于「设置 › 摘要」。SON-09 已合并首次引导、登录项控制和独立 preview ZIP；本机安装与登录项启停已验证，注销后自启动和正式分发仍待验收。多来源、听音与发布边界统一见 [SON-10 验收矩阵](docs/qa/son10-release-acceptance.md)。交付进度、依赖和验收边界见 [项目状态](docs/STATUS.md)。

```sh
bash scripts/build-app.sh
open dist/Sonori.app
```

在「设置 › 来源」开启自动发现，勾选候选后按「确认接收所选会话」；也可在「高级」手动选择文件。自动发现默认关闭，不会自动接收新会话。关闭某来源会暂停读取；关闭自动发现只停止新候选发现，已有连接仍接收。首次及离线补收静默入箱；在历史中选择回报加入队列后，从菜单栏或播放菜单点击「继续」。后续新回报遵循自动播报与勿扰设置。一个 Codex 原生会话 ID 对应一个档案；昵称不是身份。当前范围为本地安装，不读取登录凭据，不宣称自动识别云端账号。

数据独立保存在 `~/Library/Application Support/Sonori/inbox-v1.json`，偏好 bundle ID 为 `com.sonori.agentvoice`；不使用网络监听端口或自动更新源；安装后可在通用设置显式启用独立登录项；可选文本服务凭据独立存于 `com.sonori.agentvoice.text-service` 钥匙串，声音服务商凭据分别存于 `com.sonori.agentvoice.voice.<provider>`。重启保留队列但暂停，点击继续从当前回报开头恢复。收件箱保留原文，摘要／译文可对照；全文最多朗读 11800 字符，超长明确失败且保留原文。默认失败不换声；只有显式允许备用声音时才尝试同语言 Edge／系统声音，历史记录实际声音与备用原因。

构建脚本生成本机架构的 ad-hoc 签名 App；不是 Developer ID 签名、公证或公开发行。运行产物不需要 Swift、Python、源码 checkout 或个人 API Key。

```sh
swift build
swift test
```

构建和默认测试不加载凭据、不调用真实供应商、不启动 VibeBuddy。语音 API 的可用性需另行真实验收。

Antigravity CLI 入口选择 `~/.gemini/antigravity-cli/conversations/` 内的会话 `.db`，同时只读配套全文和空闲状态；仅接收最新可验证终态。Bot 入口选择 Grok Bot 客户端 `sand-client-persistence` 内的直接会话 `.blob`，按同账号名册确认 bot 身份，不读取登录凭据、不跟随账号切换，历史范围以缓存实际保留为限。两种来源首次接入均静默补收。应用睡眠后也静默恢复，避免积压回报连续朗读。

Cursor 只读 `projects/*/agent-transcripts/<uuid>/<uuid>.jsonl`：最后一条是 assistant 且文件静止 30 秒才推定完成，不读 chats、IDE 数据库或 hooks。Codex 同一已确认身份的文件轮换自动跟进，新的会话身份仍要确认。Grok 首次确认后固定缓存账号范围；多账号无法确定时通过高级手动选择，不能自动切换账号。

Yobiru 入口选择已有 receiver 的 `inbox/*.json`，确认已认证主机与 `from_agent` 后，只读监听同一身份的后续回报。保留原生消息 ID，不发送、ack、执行消息或更改 receiver 配置。只有有效策略 `now` 且未 ack 的新鲜回报允许自动入队；`batch` / `none`、首次及离线补收保持静默。需已有 Yobiru 安装；本功能不代办登录或远端配对。详见 [多来源模拟与 Yobiru 验收](docs/qa/yobiru-source-acceptance.md)。

在「设置 › 摘要」选择兼容服务完整 HTTPS 地址、模型并通过安全输入框保存专用 API Key；默认未配置、不会发送正文。每个 agent 的「声音设置」可选全文／摘要和原语言／跟随音色／中文／英文／日文／韩语。处理在播放时发生，入队保存当时配置；原语言摘要失败回退原文并注明，翻译失败停止该条，语言与音色不兼容不换声。已生成的待播文本在重启后复用，不再请求模型；请求中被退出的任务可能在手动恢复时重新请求。详情保留生成时间、模型、目标语言和原文。当前未验证真实模型服务质量，见 [SON-08 验收](docs/qa/summary-language.md)。
