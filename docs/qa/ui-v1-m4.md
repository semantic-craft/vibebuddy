# UI v1 M4：Grok 与韩语验收

日期：2026-10-12（Asia/Shanghai）。基线：`fc8b4c72cf3e4a15ffe5dcb4ed6c3c91f5313313`（M3 合并）。范围仅 issue #5 / SPEC §3、§7、§8 M4。

## 实现与来源

- [x] Grok POST `/v1/tts`：Bearer 鉴权、JSON `text / voice_id / language`，接收原始 MP3。API 不接受 model 字段；本地 `tts` 仅用于路由元数据。单次文本上限 60000，应用队列沿用已有分块限制。
- [x] GET `/v1/tts/voices` 解码 `voices[].voice_id / name / language`；配置 Sonori Grok Key 后，声音侧栏刷新实际目录。离线目录提供 Ara、Eve、Leo、Rex、Sal；所有音色可以在韩语标签绑定 `ko-KR`。
- [x] Grok 服务商可连接、测试，凭据只由 `com.sonori.agentvoice.voice.grok`（account `api-key`）读取；不读取环境变量或其他 App 的 Key。
- [x] VoiceLanguage.korean、ReadingLanguage.ko；Edge SunHi / InJoon、韩语试听、重播前缀、摘要提示词及显式备用的韩语 Edge 路由。

官方依据（本次读取）：[Text to Speech](https://docs.x.ai/developers/model-capabilities/audio/text-to-speech)、[Voice REST reference](https://docs.x.ai/developers/rest-api-reference/inference/voice)。请求使用文档必填字段，省略 output_format 使用默认 MP3；404（不存在音色）映射 configuration，401 rejected，429 rateLimited，5xx transport，不回显服务商响应正文。

## 自动化验证

- [x] `swift build` 通过。
- [x] `swift test` 全量通过；既有需要外部资源的 opt-in 测试维持跳过。
- [x] Grok URLProtocol stub：地址、方法、请求头、仅三个请求字段、ko、原始字节、音色列表、坏 JSON、401 / 404 / 429 / 500 / 503（POST 与 GET）。
- [x] 韩语侧栏真实分组与绑定、服务商顺序、语言编码、韩语摘要提示词。
- [x] 测试不读真实 Key、不调用真实服务；真实 Edge 验收单独运行。

## 本机试听证据

- **Grok：待真机。** 只检查 Sonori 指定钥匙串条目是否存在，返回 item-not-found（44），未读取或输出密钥内容；无可用 Sonori Key，未调用真实 Grok。
- **韩语 Edge：本机实际播放完成；人耳确认待真机。** 运行 `.build/debug/Sonori --korean-audio-smoke`，使用临时收件箱、空内存凭据、关闭来源监控，不安装应用。固定文本：`음성 미리 듣기입니다. 작업이 완료되었습니다.`，音色 SunHi。
- 2026-10-12 10:51（Asia/Shanghai），run ID `B9266C76-9755-4E9D-B0B3-3AB9BD6D4C1D`：`playback=played`、`actualProvider=edgeTTS`、`language=ko-KR`、未读状态保留、无备用。验收进程自行退出。
- 原始证据：[ui-v1-m4-korean.json](evidence/ui-v1-m4-korean.json)，包含对应可执行文件 SHA256。自动记录 `userListening=unverified`，不推断用户听到或音质达标。

## 待人工验收

- [ ] 保存 Sonori 自己的 Grok Key，在服务商页测试，随后阵容试听一条 Grok。
- [ ] 人耳确认韩语 SunHi 发声与内容；InJoon 的实际音质同样尚未试听。

此 PR 只请求 review 与 squash 合并，不执行合并；没有 M5 来源或 M6 进展分级实现。
