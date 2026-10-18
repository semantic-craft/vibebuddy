# 声音代码移植

> 历史移植记录；当前产品只保留 SonoriAudio、SonoriCore 和 SonoriApp。未使用的 SonoriUI 及风格/persona 路径已在审阅修复中删除；下文描述的是移植时状态，来源许可记录仍保留。当前进度见 [HANDOFF](HANDOFF.md)。

来源版本和逐文件 SHA-256 见 [manifest](port-manifest.json)。源代码按 MIT 许可复制，原仓库不变。

## 已迁移

SonoriAudio：Qwen、OpenAI、Doubao、MiniMax、Gemini 适配器；音频错误分类、PCM/WAV 处理、分段合成、音色目录、语言与风格、单路播放任务队列。SonoriUI 已移植原生音频播放器和可搜索音色选择控件，尚未接入产品主窗口。

VoiceProvider 只保留身份和显示名；凭据由调用者显式传入，不访问旧钥匙串、偏好或环境。VoiceLanguage 从旧 KeychainStore 中单独提取；Qwen 端点校验从 realtime session 单独提取，没有引入实时对话。

## 有意改变

SpeechSynthesisConfiguration 保留显式 voiceID，风格不覆盖它，语言不兼容不静默换音色。UI 应在入队前校验语言；自定义音色的语言兼容性不能仅靠静态目录证明。

## 后续复用范围

- ReadAloud.swift 已拆出：逐条显式传入声音配置，调用者注入凭据解析器；保留播放、试听互斥和暂停恢复。SON-07 负责长全文及收件箱状态接线。重播入口允许调用者传入当前档案配置，未传时沿用上次配置。
- VoicePicker.swift 已拆出：保留搜索、分组和自定义 ID，移除 MacTheme 依赖，提供 public init；SON-06 负责产品页面接线。
- CompletionSummary*：文本摘要、语言与错误分类；拆除会话监控耦合，见 SON-08。
- GrokBotResultInbox/GrokBotInboxJournal/CacheMonitor、Codex 与 Antigravity 解析：归接入及收件箱票据，不把整个 SessionStore 搬入声音库。

## 现有限制

继承的供应商协议、模型名称与静态音色目录只是该源版本的实现，不代表当前真实服务均可用。默认测试不访问外网或个人凭据。分段总长 2000 字符，全文与音频输出仍待 SON-07。队列容量仍是 10，溢出回调由产品层承接；不能把队列当作持久收件箱。

## 本机 App 接线（2026-10-12）

新增 SonoriCore 与 SonoriApp，不修改已移植的源文件。当前主播放器使用 macOS AVSpeechSynthesizer；原云端 ReadAloud 和 VoicePicker 保留在 SonoriUI，尚未开放到产品设置。CodexSource 为独立只读实现，参照旧 CodexCompletionReader 的轮次边界，不依赖或复制旧应用运行状态。

声音移植 manifest 记录原移植批次，不用新 App 文件覆盖旧哈希。新增代码验收见 [native-app-loop](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/native-app-loop.md)。

后续移植增加 AntigravityNative（CSQLite、Sonori 私有快照和严格全文解析）及 Bot 缓存结构适配；源提交仍为 manifest 标明的版本。没有移植旧应用凭据、控制器或监听端口。见[来源续接验收](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/source-app-continuation.md)。

## SON-08 文本处理边界

ReportTextService 参照 CompletionSummaryHTTP 的证据限定、无重定向、严格终态解码重写，保留原文与生成结果分离。未搬入开发会话身份、标题、上下文、12 秒来源生命周期、旧模型或凭据默认值。服务仅接收一条回报正文，使用用户选择的 HTTPS Chat Completions 兼容端点、模型及 Sonori 独立钥匙串；与系统音色/语音供应商解耦。新增哈希见 manifest；原移植批次哈希与并行改动不由本轮覆盖。
