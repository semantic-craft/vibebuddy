# VibeBuddy

**VibeBuddy**（原名 Sonori），Voices for Your Agents.

为不同智能体指定声音，接收并播报回报。保留来源许可。

- [安装、升级与卸载](docs/INSTALL.md)
- [架构说明](docs/ARCHITECTURE.md)
- [开发与代理约定](AGENTS.md)
- [现行决策](docs/DECISIONS.md)
- [设计规范](docs/DESIGN-SPEC.md)

VibeBuddy 常驻 macOS 菜单栏：面板提供播报状态、暂停／继续、跳过、勿扰与待播放数量；「阵容…」（⌘L）打开平台／说话者列表，在右侧检查器配置声音。菜单栏面板列出最近几条回报，可重播或复制原文。「设置…」（⌘,）提供通用、平台、声音与摘要、播报风格、播报、状态与关于。关闭全部窗口后仍留在菜单栏；打开阵容或设置时临时显示 Dock 图标。顶部胶囊浮层可在通用设置关闭。

**系统要求：macOS 14（Sonoma）或更高版本。** 不需要任何 API Key 也能出声：首次引导默认使用系统自带声音；Edge TTS 无需密钥；云端合成失败明确报错，不暗中切换为系统声音。自己的声音或摘要服务密钥在「设置」里填写，存进本机钥匙串。

DeepSeek 可同时用于语音播报、试听、语音摘要和静音简报撰稿。在「设置 › 声音与摘要」配置一份 DeepSeek API Key，摘要引擎选 DeepSeek；阵容声音抽屉可选海星（`stella`，女声）或暗潮（`tide`，男声）。文本使用 `deepseek-flash` 非思考模式；语音自动识别语种，暂不支持语速、音高与演绎调节。合成失败会报告错误，不自动换成系统声音。协议与支持语种见 [DeepSeek 语音合成文档](https://api-docs.deepseek.com/zh-cn/guides/tts/)。

```sh
bash scripts/build-app.sh
python3 scripts/app-lifecycle.py run --preview lineup
```

Codex 和 Antigravity 在「设置 › 平台」里一键安装钩子（分别写 `~/.codex/hooks.json` 与 `~/.gemini/config/hooks.json`，先备份、只增删 VibeBuddy 自己的条目并自动清理旧版 Sonori 条目）。DeepSeek Harness 无需插件，开启后只读增量监听 `~/.dsh/sessions`：接收新回合完成或需要确认时的正文，不修改会话文件、不保存正文副本、不补播历史。Codex 的钩子自带正文；Antigravity（桌面 App 2.6.0 起、IDE、agy 共用）的 `Stop` 钩子不带正文，每次收到钩子按路径读一次该轮记录；中途停止、出错或达到上限的一轮不播完成。Codex 默认开启，其余平台需启用；关闭平台即不接收。新回报遵循自动播报与勿扰设置；菜单栏面板里选中回报可重播。来源按稳定身份管理，昵称不是身份。

Grok Bot（桌面聊天 App）没有本机 Hook：在「设置 › 平台」开启后，VibeBuddy 用 FSEvents 监视它的客户端缓存目录，只读 Bot 名册和私聊记录，开启之后的新消息才播；每个 Bot 是一位说话者，可各配声音；群聊不播，不读登录信息，回复只在内存。

Herdr（终端里跑多个智能体的工作区）只报告智能体状态：在「设置 › 平台」开启后，VibeBuddy 连接 Herdr 的本机 socket，智能体完成和等你确认时各播一句固定短句，不读窗格内容；每个智能体在每个项目是一位说话者。已由 VibeBuddy 原生接入的智能体平台在 Herdr 里不重复播。

说话者与设置保存在 `~/Library/Application Support/VibeBuddy/state.json`（首次升级时自动无损迁移旧版 `Sonori` 的 `state.json`、钥匙串与 Hook 配置，并保留原目录以便回滚）；回报只在内存中，不留历史（每个会话保留最新 2 条、最多 15 个会话，待播和置顶的不裁）。偏好 bundle ID 为 `com.vibebuddy.mac`；Hook 接收仅监听本机回环端口 `127.0.0.1:9876`；内置 GitHub Releases 自动更新检查，正式版经 SHA-256、Developer ID 签名与公证校验后支持原位替换并在 `.VibeBuddy-backups` 保留最近 3 份 `.zip` 备份；服务商凭据统一存于 `com.vibebuddy.mac.credentials` 钥匙串条目（自动从旧版 `com.sonori.agentvoice.credentials` 迁入）。重启不保留队列和回报。单条原始回报正文上限 256 KiB，摘要按语种与播报层级限制句数与字数；超限或不合规明确报原因，不静默截断。云端语音合成失败明确报告原因，不静默降级为系统声音。

`scripts/build-app.sh` 默认生成供本地 QA 验收的 ad-hoc 签名 `dist/VibeBuddy.app`；带 `SONORI_SIGN_IDENTITY=auto` 时经 `scripts/resolve-signing.py` 校验本地证书 SHA-1 与 Provisioning Profile 并注入 CloudKit/Keychain entitlements；`scripts/notarize-release.sh` 生成经 Developer ID、Direct Profile 签名与公证的发行归档。运行产物不需要 Swift、Python、源码 checkout 或个人 API Key。

```sh
scripts/check
```

构建和默认测试不加载凭据、不调用真实供应商。语音 API 的可用性需另行真实验收。

「设置 › 播报风格」选全局播报风格与补充风格要求，阵容侧栏可给某个说话者单独覆盖。播报风格由 Rust 内核统一管理，分为**纪实文体**（标准、新闻联播、行动急电）与**角色口吻**（干练掌柜、元气捧场、毒舌主审、体面管家）两组共七档，同时驱动语音口播、屏幕简报便签与云端声线指令，只改文体和态度，不增删事实。

完成回报采用平时零开销、回合结束瞬间流式提取对话脉络（不留存完整对话）的智能分流播报：默认运行 0ms 本地预分流裁剪前序重复背景，也可在「设置 › 播报规则与时段」开启 Gemini Decision API（1.5s 超时自动回退本地）裁决切入角度与叙事节奏；文本撰稿支持 OpenAI、Gemini、DeepSeek、Qwen 四家引擎。

发布记录保存在 [GitHub Releases](https://github.com/semantic-craft/vibebuddy/releases)。仓库保留现行源码、回归测试和维护文档；`target`、`.build`、`dist` 均为可清理的本地产物。
