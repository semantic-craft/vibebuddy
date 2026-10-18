# Sonori

**Sonori Agent Voice** — Voices for Your Agents.

为不同智能体指定声音，接收并播报回报。独立于 VibeBuddy，保留来源许可。

- [安装、升级与卸载](docs/INSTALL.md)
- [进度与交接](docs/HANDOFF.md)
- [开发与代理约定](AGENTS.md)
- [决策台账](docs/DECISIONS.md)
- [Spec](docs/planning/backlog/voice-app/PRD.md)
- [Tickets](docs/planning/backlog/README.md)
- [代码移植记录](docs/PORTING.md)
- [历史移植验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/audio-port.md)

Sonori 常驻 macOS 菜单栏：面板提供播报状态、暂停／继续、跳过、勿扰与待播放数量；「阵容…」（⌘L）打开平台／说话者列表，在右侧检查器配置声音。「我的分组」用于跨平台整理；「历史…」弹出层提供筛选、原文、摘要、重播与全部标为已读。「设置…」（⌘,）提供通用、声音服务商、摘要与来源配置。关闭全部窗口后仍留在菜单栏；打开阵容或设置时临时显示 Dock 图标。顶部胶囊浮层可在通用设置关闭。

**系统要求：macOS 14（Sonoma）或更高版本。** 不需要任何 API Key 也能出声：首次引导默认使用系统自带声音；Edge TTS 无需密钥，失败时自动改用系统声音并在阵容中提示。自己的声音或摘要服务密钥在「设置」里填写，存进本机钥匙串。

当前进度与剩余工作只在 [HANDOFF](docs/HANDOFF.md) 维护；真实验收证据见 [SON-10 矩阵](docs/qa/son10-release-acceptance.md)。

```sh
bash scripts/build-app.sh
python3 scripts/app-lifecycle.py run --preview lineup
```

在「设置 › 来源」控制各平台的接收行为。Codex、Cursor、Antigravity 会话默认自动接收，平台详情可关闭；Grok／Yobiru 保留首次账号确认。新增来源默认关闭，启用后才接入；也可在高级入口手动选择文件。关闭来源会暂停读取。首次及离线补收静默入箱，后续新回报遵循自动播报与勿扰设置；在历史中选择回报加入队列后，可从菜单栏或播放菜单点击「继续」。来源按稳定身份管理，昵称不是身份。ZCode 额度查询可显式复用已有客户端登录或使用手动 Key，其支持范围见[接入说明与验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/zcode-deepseek-20261015/README.md)。

数据独立保存在 `~/Library/Application Support/Sonori/inbox.sqlite`（系统 SQLite；首次启动自动迁移旧版 `inbox-v1.json`，原文件改名为 `.migrated-<时间>` 备份、不删除），偏好 bundle ID 为 `com.sonori.agentvoice`；不使用网络监听端口或自动更新源；安装后可在通用设置显式启用独立登录项；可选文本服务凭据独立存于 `com.sonori.agentvoice.text-service` 钥匙串，声音服务商凭据分别存于 `com.sonori.agentvoice.voice.<provider>`。重启保留队列但暂停，点击继续从当前回报开头恢复。收件箱保留原文，摘要／译文可对照；全文最多朗读 11800 字符，超长明确失败且保留原文。默认失败不换声；只有显式允许备用声音时才尝试同语言 Edge／系统声音，历史记录实际声音与备用原因。

构建脚本生成本机架构的 ad-hoc 签名 App；不是 Developer ID 签名、公证或公开发行。运行产物不需要 Swift、Python、源码 checkout 或个人 API Key。

```sh
swift build
swift test
```

构建和默认测试不加载凭据、不调用真实供应商、不启动 VibeBuddy。语音 API 的可用性需另行真实验收。

Antigravity CLI 入口选择 `~/.gemini/antigravity-cli/conversations/` 内的会话 `.db`，同时只读配套全文和空闲状态；仅接收最新可验证终态。Bot 入口选择 Grok Bot 客户端 `sand-client-persistence` 内的直接会话 `.blob`，按同账号名册确认 bot 身份，不读取登录凭据、不跟随账号切换，历史范围以缓存实际保留为限。两种来源首次接入均静默补收。应用睡眠后也静默恢复，避免积压回报连续朗读。

Cursor 只读 `projects/*/agent-transcripts/<uuid>/<uuid>.jsonl`：最后一条是 assistant 且文件静止 30 秒才推定完成，不读 chats、IDE 数据库或 hooks。Codex 同一已确认身份的文件轮换自动跟进，新的会话身份仍要确认。Grok 首次确认后固定缓存账号范围；多账号无法确定时通过高级手动选择，不能自动切换账号。

Yobiru 入口选择已有 receiver 的 `inbox/*.json`，确认已认证主机与 `from_agent` 后，只读监听同一身份的后续回报。保留原生消息 ID，不发送、ack、执行消息或更改 receiver 配置。只有有效策略 `now` 且未 ack 的新鲜回报允许自动入队；`batch` / `none`、首次及离线补收保持静默。需已有 Yobiru 安装；本功能不代办登录或远端配对。详见 [多来源模拟与 Yobiru 验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/yobiru-source-acceptance.md)。

在「设置 › 摘要」选择兼容服务完整 HTTPS 地址、模型并通过安全输入框保存专用 API Key；默认未配置、不会发送正文。每个 agent 的「声音设置」可选全文／摘要和原语言／跟随音色／中文／英文／日文／韩语。处理在播放时发生，入队保存当时配置；原语言摘要失败回退原文并注明，翻译失败停止该条，语言与音色不兼容不换声。已生成的待播文本在重启后复用，不再请求模型；请求中被退出的任务可能在手动恢复时重新请求。详情保留生成时间、模型、目标语言和原文。早期边界见 [SON-08 验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/summary-language.md)；后续真实样例和仍待确认的质量问题以 [HANDOFF](docs/HANDOFF.md) 及其 QA 链接为准。
