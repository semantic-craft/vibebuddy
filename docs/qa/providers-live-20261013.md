# 服务商真实自检（2026-10-13）

**续接后：七家云端 TTS 加 Edge 均已在正常 App 中连接成功。** 用户确认完成 1Password Touch ID 后，本轮从 op 取得 OpenAI/MiMo/Grok/Gemini 凭据，通过 App 安全输入框保存 OpenAI、MiMo、普通构建的 Grok 与 Gemini 摘要配置；其它已有服务商也在本轮构建中重新连接测试通过。Grok/OpenAI 专用 ASR 与 Gemini 音频转写通过，MiMo ASR 返回 HTTP 402，未充值。摘要中文样例事实保留良好，日语样例存在“真实来源”被译为“实际音源”的范围偏差，保留质量风险。剩余 GUI 流程受到 Mac 锁屏阻塞，完整 SON-10 尚未通过。

## 请求和凭据边界

- 用 `op item list --format json` 找条目；`op item get --format json` 的输出由子进程管道直接解析，只保留选定字段于内存。工具输出只包含条目/字段元数据和成功/失败，没有输出字段值。
- 找到 Google Gemini LLM、xAI Grok Sonori ASR/TTS、MiniMax LLM、百炼 Qwen CLI、豆包 Speech ASR/TTS、OpenAI LLM、小米 MiMo Token Plan 条目。没有使用登录密码或旧密钥。
- 日语样句为「こんにちは。ソノリの音声テストが完了しました。」；MiMo 中文样句为「你好，Sonori 语音测试完成。」。网络请求只发送固定样句（上述及 App 自带中日韩连接/试听文本），没有发送真实回报正文。
- 六家云端和 Edge 使用当前仓库 `Sources/SonoriAudio/*.swift` 编译出的临时探针，调用生产 `SpeechSynthesis.synthesizer`。key 只在子进程环境内存中传递，异常只记分级枚举。MP3/WAV 样例留在 `/tmp/sonori-live-20261013/`，不进 Git。
- MiMo 首轮使用 Python 官方接口探针；续接已使用当前生产 `MiMoSpeechSynthesizer` 合成中文音频，并由 AVAudioPlayer 解码确认（19080 bytes，2.560s）。本轮 App 的连接测试也通过。
- API key 没有写入代码、普通文件、日志或 Git。op 读取和探针传递阶段只在内存；用户本轮要求“配进 App”的持久配置由 App 自己保存到 Sonori 专属钥匙串。没有用外部工具读取其它 App 的钥匙串，没有修改 1Password 条目或全局环境。Edge/摘要披露由 App 确认，测试只发固定样句。

## 逐家结果

| 服务商 | API 自检 | 音色／模型 | 音频证据 | App 配置状态 |
|---|---|---|---|---|
| Gemini | 通过，日语 | Kore / gemini-3.8-flash-lite-tts | 182754 bytes，3.680s，AVAudioPlayer 可解码 | 保留现有 key；App 中文连接测试通过，显示「已连接」 |
| Grok (xAI) | 通过，日语 | ara / tts | 57216 bytes，3.576s，AVAudioPlayer 可解码 | 续接在普通构建安全字段保存 op key，连接成功；日语 Ara 试听已触发 |
| MiniMax | 通过，日语 | Japanese_DependableWoman / speech-2.8-turbo | 63348 bytes，3.852s，AVAudioPlayer 可解码 | 保留现有 key；App 中文连接测试通过，显示「已连接」 |
| 豆包 | 通过，日语 | zh_female_linjianvhai_uranus_bigtts / seed-tts-2.0 | 37293 bytes，4.656s，AVAudioPlayer 可解码 | 保留现有 key；App 中文连接测试通过，显示「已连接」 |
| OpenAI | 通过，日语 | marin / gpt-4o-mini-tts | 69120 bytes，4.320s，AVAudioPlayer 可解码 | 续接已通过安全输入框保存；在本轮正常构建重新打开后仍已保存，连接测试通过 |
| 千问 | CLI key 探针被拒；原 App 配置连接通过，日语试听完成 | longanfengyue / qwen-audio-3.1-tts-flash，国内端点 | 原探针 `rejected`；App 临时选择「龙安风悦 3.1」日语并试听，出现停止按钮，结束后千问仍为「已连接」 | 保留现有可用 key，未覆盖成 CLI key；已完成中文连接和日语试听，恢复说话者 Ara |
| 微软 Edge | 通过，日语；App 中文连接测试通过 | ja-JP-NanamiNeural / edge-neural | 32688 bytes，5.448s，AVAudioPlayer 可解码 | 先取消首次确认，再允许固定样句，显示「已连接」与「连接成功，已收到音频」 |
| 小米 MiMo | 通过，中文女声 | 茉莉 / mimo-v2.5-tts | 续接生产 Swift 合成器：19080 bytes，AVAudioPlayer 可解码，2.560s；首轮官方接口探针：20040 bytes，2.616s | 续接已保存到 App 专属钥匙串，正常构建显示「已连接」；未提供日语预设 |
| 系统声音 | 未另测 | 系统离线供应商 | 本轮未做日语系统声音验收 | 仍保留离线入口，未改变日语声音分配 |
| DeepSeek | 不适用 | 只有文本能力，`SpeechSynthesis.support` 返回 nil | 无语音适配器 | 没有伪装成语音供应商 |

原 App 的 Gemini、MiniMax、豆包、千问、Grok 连接均显示「连接成功，已收到音频」：[总览](son10-live-evidence-20261013/providers-app-connected.png)、[Gemini](son10-live-evidence-20261013/gemini-app-connected.png)、[MiniMax](son10-live-evidence-20261013/minimax-app-connected.png)、[豆包](son10-live-evidence-20261013/doubao-app-connected.png)、[千问](son10-live-evidence-20261013/qwen-app-connected.png)、[千问日语](son10-live-evidence-20261013/qwen-japanese-preview.png)、[Grok](son10-live-evidence-20261013/grok-app-connected.png)。该组首轮截图来自原 App。续接本轮构建的八家连接及摘要已补证：[总览](son10-live-evidence-20261013/all-providers-normal-connected.png)、[OpenAI](son10-live-evidence-20261013/openai-normal-app-connected.png)、[MiMo](son10-live-evidence-20261013/mimo-app-connected.png)、[Grok](son10-live-evidence-20261013/grok-normal-app-connected.png)、[摘要](son10-live-evidence-20261013/summary-gemini-connected.png)。

结构化证据：[TTS 结果](son10-live-evidence-20261013/providers-tts.jsonl)、[MiMo](son10-live-evidence-20261013/mimo.json)。API 成功与时长不代表女声听感或日语发音经人耳确认；Grok 的性别未由供应商文档标定，沿用 VOICE-CAST 的 Ara。

## 实现与验证

新增 MiMo provider、固定音色目录和 base64 MP3 适配器，复用既有分块、请求大小限制、错误分级及禁止 HTTP 重定向的传输。不新增麦克风、录音、ASR 产品界面、声音克隆或自动改写。开发变量增加 `OPENAI_API_KEY` / `MIMO_API_KEY`，`.envrc.example` 补完整白名单；这只是接入能力，未宣称实际 Environment 已配齐。

`swift build`、`swift test`、打包和设计检查通过；170 XCTest（8 个既有跳过），48 Swift Testing，零失败。新版本隔离检查 47/47，通过界面看到 MiMo 连接入口：[隔离设置截图](son10-live-evidence-20261013/providers-isolated.png)、[验证身份](son10-live-evidence-20261013/validation.json)。隔离模式没有真实 key。

## 续接的 ASR 与摘要自检

| 自检 | 结果 | 本轮证据 |
|---|---|---|
| Grok / grok-voice-transcribe-2.0，日语 | HTTP 200，转写匹配固定样句 | 「こんにちは。ソノリの音声テストが完了しました。」 |
| OpenAI / gpt-4o-transcribe，日语 | HTTP 200，转写匹配固定样句 | 「こんにちは、ソノリの音声テストが完了しました。」 |
| Gemini / gemini-3.8-flash，音频理解转写 | HTTP 200，转写匹配；属于通用音频理解，不宣称专用 Cloud STT 接入 | 「こんにちは、ソノリの音声テストが完了しました。」 |
| MiMo / mimo-v2.5-asr，中文 | HTTP 402，未通过；未充值或切换计费路径 | TTS 同一 key 成功，不能把 ASR 402 写成凭据无效或 ASR 可用 |
| Gemini 中文摘要 | 生产 ReportTextService 解码及语言检查通过，人工逐句对照保留事实 | 构建成功、18 项通过、2 项跳过、来源/听感未验证、未发布/待确认均保留 |
| Gemini 日语摘要 | 接口/解码/语言检查通过，质量部分通过 | 数字、跳过、未验证、未发布保留；“真实来源”变成“実際の音源”，含义收窄，不能宣称译文完全准确 |
| App 摘要连接 | 已保存 Gemini / gemini-3.8-flash，披露后固定测试返回摘要 | 默认朗读仍按配置前的设置，不由代理开启全局摘要朗读 |

输入为新合成的 2–4 秒固定样例，没有真实麦克风录音或回报。摘要使用「构建通过，18项测试通过，2项跳过。真实来源和人耳听感尚未验证。尚未发布；等待用户确认。」及明确区分的任务要求；原文和输出均在 [生产自检 JSONL](son10-live-evidence-20261013/resumed-api.jsonl)。[三家 ASR](son10-live-evidence-20261013/asr-resumed.json)、[Gemini 音频转写](son10-live-evidence-20261013/gemini-audio-transcription.json)。这些是接口验收，不新增 Sonori ASR/录音产品界面；其它家的 ASR 没有本轮证据。

## 当前限制与待接续

1. MiMo ASR HTTP 402 仍需账户侧处理；本轮不做充值。没有日语预设的 MiMo 只记中文 TTS 可用，不假装满足日语女声标准。
2. 日语摘要“真实来源”一词含义有偏差，只记录质量风险，不改无关摘要代码。
3. 本轮 normal dist 使用与当前安装包一致的 Apple Development 签名后，可以正常打开声音设置并连接所有供应商。首轮 [钥匙串阻塞栈](son10-live-evidence-20261013/keychain-stack.txt) 保留；同时用户已完成 op 认证，未做单变量 A/B，不能认定签名是唯一根因。未改 ACL，没有替换 Applications 内的 App。
4. Mac 随后锁定，韩语重新试听、完整 VoiceOver/键盘、胶囊与 Space 等 GUI 补验暂不能继续；已播放日语 Ara/Aoede 的人耳确认仍等待用户回答。

接口依据：[MiMo TTS](https://mimo.mi.com/docs/en-US/api/audio/tts)、[MiMo ASR](https://mimo.mi.com/docs/en-US/api/audio/Speech-Recognition)、[Grok ASR](https://docs.x.ai/developers/model-capabilities/audio/speech-to-text)。声音分配仍以 [VOICE-CAST](../VOICE-CAST.md) 为准。

续接接口依据：[OpenAI 文件转写](https://developers.openai.com/api/docs/guides/speech-to-text)、[Gemini 音频理解](https://ai.google.dev/gemini-api/docs/audio)。
