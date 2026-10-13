# 服务商真实自检（2026-10-13）

**已取得真实 API 证据；尚未完成全部 App 配置。** 本轮用户明确授权通过 `op` 读取 1Password 的 API key、进行最小收费请求和配置 Sonori。初次读取成功，随后 1Password 要求 Touch ID（“Allow ChatGPT to get CLI access”），后续 `op` 请求超时，OpenAI/MiMo 的 App 内保存、千问其它凭据核对及 ASR/摘要自检仍受此阻塞。不能把下表 API 成功当作 App 配置已保存。

## 请求和凭据边界

- 用 `op item list --format json` 找条目；`op item get --format json` 的输出由子进程管道直接解析，只保留选定字段于内存。工具输出只包含条目/字段元数据和成功/失败，没有输出字段值。
- 找到 Google Gemini LLM、xAI Grok Sonori ASR/TTS、MiniMax LLM、百炼 Qwen CLI、豆包 Speech ASR/TTS、OpenAI LLM、小米 MiMo Token Plan 条目。没有使用登录密码或旧密钥。
- 日语样句为「こんにちは。ソノリの音声テストが完了しました。」；MiMo 中文样句为「你好，Sonori 语音测试完成。」。网络请求只发送固定样句（上述及 App 自带中日韩连接/试听文本），没有发送真实回报正文。
- 六家云端和 Edge 使用当前仓库 `Sources/SonoriAudio/*.swift` 编译出的临时探针，调用生产 `SpeechSynthesis.synthesizer`。key 只在子进程环境内存中传递，异常只记分级枚举。MP3/WAV 样例留在 `/tmp/sonori-live-20261013/`，不进 Git。
- MiMo 初次实测使用 Python 标准库请求官方接口；新增适配器有 wire-contract 和不完整/无效音频回归，但因后续认证阻塞，**新增 Swift MiMo 适配器尚未用真实 key 复验**。
- 没有新增 API key 写入文件、代码、日志、Git 或本机钥匙串。App 原有的五家配置通过 App 自身连接测试确认，未用外部工具读取其钥匙串内容；获取新的 key 始终只用 op。Edge 允许发送标记通过 App 的首次确认保存。

## 逐家结果

| 服务商 | API 自检 | 音色／模型 | 音频证据 | App 配置状态 |
|---|---|---|---|---|
| Gemini | 通过，日语 | Kore / gemini-3.8-flash-lite-tts | 182754 bytes，3.680s，AVAudioPlayer 可解码 | 保留现有 key；App 中文连接测试通过，显示「已连接」 |
| Grok (xAI) | 通过，日语 | ara / tts | 57216 bytes，3.576s，AVAudioPlayer 可解码 | 原 App 试听后状态变为「已连接」；日语 Ara 分配恢复 |
| MiniMax | 通过，日语 | Japanese_DependableWoman / speech-2.8-turbo | 63348 bytes，3.852s，AVAudioPlayer 可解码 | 保留现有 key；App 中文连接测试通过，显示「已连接」 |
| 豆包 | 通过，日语 | zh_female_linjianvhai_uranus_bigtts / seed-tts-2.0 | 37293 bytes，4.656s，AVAudioPlayer 可解码 | 保留现有 key；App 中文连接测试通过，显示「已连接」 |
| OpenAI | 通过，日语 | marin / gpt-4o-mini-tts | 69120 bytes，4.320s，AVAudioPlayer 可解码 | 仍未连接；打开安全输入窗口后 `op` 要求 Touch ID，未保存 |
| 千问 | CLI key 探针被拒；原 App 配置连接通过，日语试听完成 | longanfengyue / qwen-audio-3.1-tts-flash，国内端点 | 原探针 `rejected`；App 临时选择「龙安风悦 3.1」日语并试听，出现停止按钮，结束后千问仍为「已连接」 | 保留现有可用 key，未覆盖成 CLI key；已完成中文连接和日语试听，恢复说话者 Ara |
| 微软 Edge | 通过，日语；App 中文连接测试通过 | ja-JP-NanamiNeural / edge-neural | 32688 bytes，5.448s，AVAudioPlayer 可解码 | 先取消首次确认，再允许固定样句，显示「已连接」与「连接成功，已收到音频」 |
| 小米 MiMo | 通过，中文女声 | 茉莉 / mimo-v2.5-tts | 20040 bytes，afinfo 确认可解码 MP3，2.616s | 新版本已有入口与 8 个中英音色；本轮尚未保存 key；未提供日语预设 |
| 系统声音 | 未另测 | 系统离线供应商 | 本轮未做日语系统声音验收 | 仍保留离线入口，未改变日语声音分配 |
| DeepSeek | 不适用 | 只有文本能力，`SpeechSynthesis.support` 返回 nil | 无语音适配器 | 没有伪装成语音供应商 |

原 App 的 Gemini、MiniMax、豆包、千问、Grok 连接均显示「连接成功，已收到音频」：[总览](son10-live-evidence-20261013/providers-app-connected.png)、[Gemini](son10-live-evidence-20261013/gemini-app-connected.png)、[MiniMax](son10-live-evidence-20261013/minimax-app-connected.png)、[豆包](son10-live-evidence-20261013/doubao-app-connected.png)、[千问](son10-live-evidence-20261013/qwen-app-connected.png)、[千问日语](son10-live-evidence-20261013/qwen-japanese-preview.png)、[Grok](son10-live-evidence-20261013/grok-app-connected.png)。这些截图来自原已运行/恢复的 App，不代表新增 Swift MiMo 已完成真实配置。

结构化证据：[TTS 结果](son10-live-evidence-20261013/providers-tts.jsonl)、[MiMo](son10-live-evidence-20261013/mimo.json)。API 成功与时长不代表女声听感或日语发音经人耳确认；Grok 的性别未由供应商文档标定，沿用 VOICE-CAST 的 Ara。

## 实现与验证

新增 MiMo provider、固定音色目录和 base64 MP3 适配器，复用既有分块、请求大小限制、错误分级及禁止 HTTP 重定向的传输。不新增麦克风、录音、ASR 产品界面、声音克隆或自动改写。开发变量增加 `OPENAI_API_KEY` / `MIMO_API_KEY`，`.envrc.example` 补完整白名单；这只是接入能力，未宣称实际 Environment 已配齐。

`swift build`、`swift test`、打包和设计检查通过；170 XCTest（8 个既有跳过），48 Swift Testing，零失败。新版本隔离检查 47/47，通过界面看到 MiMo 连接入口：[隔离设置截图](son10-live-evidence-20261013/providers-isolated.png)、[验证身份](son10-live-evidence-20261013/validation.json)。隔离模式没有真实 key。

## 待接续

1. 用户在 1Password 完成 Touch ID 后，用 `op` 重新取得 API key，完成 OpenAI/MiMo 的 App 安全字段保存与真实连接测试。Gemini/MiniMax/豆包/千问/Grok 的原 App 连接测试已补齐。
2. 保持现有可用 Qwen 配置；如需要重配，先在 op 中核对对应条目、区域与语音模型权限，不把 CLI key 拒绝推断成服务整体不可用。
3. 用本轮合成的无隐私样例跑 Grok/OpenAI/MiMo ASR，记录文本与匹配结果；ASR 不算已经通过。Gemini 等家的 TTS 成功也不等于 ASR 通过。
4. 新 `dist` 普通启动在读取钥匙串时阻塞，采样见 [栈](son10-live-evidence-20261013/keychain-stack.txt)。未改 ACL 或请求用户提供密码；普通启动与全服务商配置仍需复验。

接口依据：[MiMo TTS](https://mimo.mi.com/docs/en-US/api/audio/tts)、[MiMo ASR](https://mimo.mi.com/docs/en-US/api/audio/Speech-Recognition)、[Grok ASR](https://docs.x.ai/developers/model-capabilities/audio/speech-to-text)。声音分配仍以 [VOICE-CAST](../VOICE-CAST.md) 为准。
