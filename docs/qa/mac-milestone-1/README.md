# Mac 里程碑 1 验收（2026-10-14）

请求 `44b8018a9de47575`。基线 `60bb5e42d2d541515454a8f3714ec2d809202fc1`（PR #90 已由其他人合并），新分支 `codex/sonori-mac-milestone-1`；交 PR，不合并、不安装生产包、不读真实模型凭据或 Codex/Cursor 配置。

## OpenCode：真实事件闭环

本机现有 CLI 已变为 OpenCode **2.0.28**，不是上轮 1.18.34；未由本任务安装或升级。先运行旧脚本：默认 managed service 遇端口冲突；增加 `--standalone` 后 CLI 能生成合成响应，但明确记录旧 file 插件配置要求目录，仍无 hook（见 baseline 两组证据）。官方迁移说明确认 V1 实现不能直接用于 V2。

修复为 V2 原生 `Plugin.define` 和事件订阅，按 `session.inbox.enqueued`、`step.started`、`text.ended`、`step.ended`、`execution.succeeded` 的真实事件结构组装稳定完成 ID。仅完整 stop 响应发送，取消、工具回合、空内容不发送；64 个会话、每条 256 KiB、4 个发送在途、2 秒发送限时；卸载中止订阅并等待有界发送。不安装任何依赖、不读取转录文件、不阻塞事件流等待 SDK HTTP。V1 入口保留为 `--opencode-major 1` 的显式选择；默认安装 V2，已知未改动 V1 自有文件可备份升级，用户修改拒绝覆盖。

真实 CLI → 原生插件 → 原生隔离 App：Codex 0.162.1 与 OpenCode 2.0.28 各一条，重试均 201/200，只存两条；随后真实 PlaybackController 保存日语摘要、进入播放管线并在静音 audio sink 完成。`cli-acceptance.json` 记录 PID、会话及原生 message/turn ID。CLI 模型为本地 SSE stub；App 文本服务为 URLProtocol stub，语音合成为内存 stub，播放为静音替身。**未调用在线模型、未产生可供人耳验收的音频。** 旧 1.18.34 的 45 秒超时根因未重新复现，不能声称该旧二进制已修复。

```sh
python3 scripts/test-hook-cli.py --app dist/Sonori.app --codex /Users/xianweizhang/.local/bin/codex --opencode /Users/xianweizhang/.opencode/bin/opencode --pipeline-fixture
```

验收使用独立 HOME / CODEX_HOME / XDG 与回环网络限制；只停止脚本自己的 App。`--hook-pipeline-fixture` 必须同时带 `--ui-smoke-test --hook-preview` 才能启用；普通产品启动不走替身。不修改生产 hooks、来源、token 或 App。

## 摘要路由与表达

新连接默认千问；只对选择千问且仍使用其官方 endpoint 的配置，发生网络、拒绝、缺 key、无效输出或语言不符后，串行尝试一次 Gemini。输入超限/配置错误不切换。取消不是失败，不触发备用；失败不做自动重试循环。手动重试先试千问，失败结果不缓存；成功结果保留既有有界缓存。主动取消会取消所属在途生成任务；共享同一生成的等待者会收到取消并可重新请求。

手选其他服务或自定义 endpoint 保持原目标；千问可关闭备用。Gemini 使用专用备用 key（可在摘要连接页输入），否则沿用 Sonori 已保存的 Gemini 语音 key。不复制真实凭据，所有验收是内存凭据。设置页披露第二个发送目标，历史保留备用原因和实际 model；两家都失败保留原文。原语言朗读仍保留既有失败后读原文策略，指定翻译失败则停止，不把原文读成目标语言。

「简洁／决策汇报」只改显示为「简短／详细」；「撒娇／慵懒」显示为「清甜／微醺」。保存值 `concise/decision/custom` 与 `coquettish/sultry` 保留，旧配置无损解码，不重写音色 ID。人设说明中英日去掉年龄化、求夸和露骨措辞，强调轻快小俏皮或慵懒温柔含蓄语气，事实、失败原因与最后行动保持明确。

## 检查

- Swift **307 项：299 通过、8 跳过、0 失败**（249 XCTest + 58 Swift Testing）。含 8 个路由/迁移/重试回归；见 tests.txt。跳过的真实服务与来源不计为通过。
- 安装器 5 项；V1 插件离线契约；V2 完成/重复/工具回合/取消/超长/跨目录/空正文检查；注册脚本 13 项、发布拒绝检查、设计及性能门禁通过。脚本均不安装依赖。
- 原生 release 打包、ad-hoc 签名通过；未复制到 Applications。
- CUA 实际打开隔离设置，确认「简短」、默认 Qwen、备用开关、独立安全输入框和“取消不切换／手选其他不切换”说明。发现新增字段挤压 footer，增加 Qwen sheet 高度、缩短标签。这里只核对本次控件，不宣称全应用 VoiceOver 或深色验收。
- 首次原生 smoke PID 6975：47 passed、1 skipped（宿主未授予前台/keyWindow）；最终独立 PID 13924 为 48/48 passed，见 smoke.json；不使用历史 PR 结果。之后仅将相同弹窗高度常量提取为 Theme token，设计检查与 release 构建再次通过。
- phone-api-v1.md 两个 JSON 块可解析，全部 schema 引用有效；未安装 JSON Schema validator，因此不声称已完成标准验证器执行。仅文档，未部署 HTTP/TLS/APNs 服务。

## 上游依据

[OpenCode V2 迁移](https://opencode.ai/v2/docs/build/plugins/migrate-v1/)、[V2 插件](https://opencode.ai/v2/docs/build/plugins/)、[V2 API](https://opencode.ai/v2/docs/api)。当前二进制 context 未暴露文档中的全部 message API，所以最终使用实测的有界原生事件，不臆造 SDK 方法。手机需求来源 [phone.md](../../specs/phone.md)，契约 [phone-api-v1.md](../../specs/phone-api-v1.md)。
