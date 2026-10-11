# Sonori

**Sonori Agent Voice** — Voices for Your Agents.

为不同智能体指定声音，接收并播报回报。独立于 VibeBuddy，保留来源许可。

- [Spec](docs/planning/backlog/voice-app/PRD.md)
- [Tickets](docs/planning/backlog/README.md)
- [代码移植记录](docs/PORTING.md)
- [验证状态](docs/qa/audio-port.md)

当前已提供本机可运行的 macOS App：系统专属声音档案、持久收件箱、按选定 Codex、Antigravity CLI 会话和 Bot 客户端缓存接收回报、串行朗读与暂停/跳过/重播。完整状态见 [本机闭环验收](docs/qa/native-app-loop.md)。最新进展见 [新回报与来源验收](docs/qa/source-app-continuation.md)。Yobiru 已提供可选的本机只读收件接入；摘要与翻译可独立配置；云端语音供应商设置和正式分发仍在 tickets 中。

```sh
bash scripts/build-app.sh
open dist/Sonori.app
```

首次点击「连接 Codex」，选择 `~/.codex/sessions/` 中明确要读取的 JSONL 会话。首次及离线补收静默入箱；选择回报加入队列后点击「继续」。后续新回报遵循自动播报与勿扰设置。右键智能体或在详情中打开声音设置。一个 Codex 原生会话 ID 对应一个档案；昵称不是身份。当前范围为本地安装，不读取登录凭据，不宣称自动识别云端账号。

数据独立保存在 `~/Library/Application Support/Sonori/inbox-v1.json`，偏好 bundle ID 为 `com.sonori.agentvoice`；不使用网络监听端口、登录项或更新源；可选文本服务凭据独立存于 `com.sonori.agentvoice.text-service` 钥匙串。重启保留队列但暂停，点击继续从当前回报开头恢复。收件箱保留原文，摘要／译文可对照；全文最多朗读 11800 字符，超长明确失败且保留原文。指定音色缺失明确失败，不自动替换。

构建脚本生成本机架构的 ad-hoc 签名 App；不是 Developer ID 签名、公证或公开发行。运行产物不需要 Swift、Python、源码 checkout 或个人 API Key。

```sh
swift build
swift test
```

构建和默认测试不加载凭据、不调用真实供应商、不启动 VibeBuddy。语音 API 的可用性需另行真实验收。

Antigravity CLI 入口选择 `~/.gemini/antigravity-cli/conversations/` 内的会话 `.db`，同时只读配套全文和空闲状态；仅接收最新可验证终态。Bot 入口选择 Grok Bot 客户端 `sand-client-persistence` 内的直接会话 `.blob`，按同账号名册确认 bot 身份，不读取登录凭据、不跟随账号切换，历史范围以缓存实际保留为限。两种来源首次接入均静默补收。应用睡眠后也静默恢复，避免积压回报连续朗读。

Yobiru 入口选择已有 receiver 的 `inbox/*.json`，确认已认证主机与 `from_agent` 后，只读监听同一身份的后续回报。保留原生消息 ID，不发送、ack、执行消息或更改 receiver 配置。只有有效策略 `now` 且未 ack 的新鲜回报允许自动入队；`batch` / `none`、首次及离线补收保持静默。需已有 Yobiru 安装；本功能不代办登录或远端配对。详见 [多来源模拟与 Yobiru 验收](docs/qa/yobiru-source-acceptance.md)。

在「接入与设置 → 摘要与翻译服务」选择兼容服务完整 HTTPS 地址、模型并通过安全输入框保存专用 API Key；默认未配置、不会发送正文。每个 agent 的「声音设置」可选全文／摘要和原语言／中文／英文／日文。处理在播放时发生，入队保存当时配置；原语言摘要失败回退原文并注明，翻译失败停止该条，语言与音色不兼容不换声。已生成的待播文本在重启后复用，不再请求模型；请求中被退出的任务可能在手动恢复时重新请求。详情保留生成时间、模型、目标语言和原文。当前未验证真实模型服务质量，见 [SON-08 验收](docs/qa/summary-language.md)。
