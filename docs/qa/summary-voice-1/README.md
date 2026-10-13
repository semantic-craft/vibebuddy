# SONORI-SUMMARY-VOICE-1

基线：main `c4f2781f43b921f76e1ccce4af162897accabb17`（已合并 PR #82）。工作分支 `codex/sonori-summary-voice-1`。授权来源：入口转达并核实用户 2026-10-14 03:05:45 的 Sonori 目标，tracked request `99445bb05308388b`。交付到 PR，不合并、不替换用户安装，不读取真实收件箱、来源或凭据。

## 行为与边界

- 摘要编辑把 `finalText` 作为唯一事实依据，需求为背景；自定义表达偏好放在独立 JSON 字段，不插入系统指令。提示词区分计划、修改、测试、提交、公开与用户确认，禁止仅因未安装、未公开或未试听生成新任务。日语使用完整日语编辑规则；无 Markdown，摘要正文最多 900 字。加本地来源前缀后的摘要若超过 900 字，失败保留原文，不截断重要限制。
- 播报前缀来自已有说话者/会话显示标题与来源，不从正文猜项目名或编造 Bot 名。日语用「标题、来源から、…との通知です」。来源随新队列项快照保存为可选字段，旧队列仍能解码。没有改变来源格式、身份、grab 接入或收件规则；现有来源 fixtures 继续回归，未做真实 grab 验收。
- 日语生成结果使用 NaturalLanguage 识别；真正进入 TTS 前再次检查正文，覆盖原语言模式、持久队列的 preparedText 和原文回退。中文不进入日语 TTS。生成失败沿用现有原文保留/回退规则：显式目标语言失败不冒充翻译；原语言回退仍受最终日语检查。语言识别有模型边界，fixture 验证不等于对所有混合语言文本的语言学保证。
- 首次连接摘要服务默认千问 `qwen3.8-flash`，沿用中国区 DashScope、`enable_thinking=false` 与现有凭据流程；不覆盖已有配置。Qwen TTS 的 persona → `instruction` 路径和每 Bot 音色风格继续复用既有实现与测试。
- 仅首次保存某个新来源、且该来源尚无任何档案/默认设置时选择日语目录默认：已配置 Gemini 优先 Aoede，其次已配置 Grok Eve；都未配置时保留 Gemini Aoede 目录建议，**不宣称连接可用，也不创建凭据**。默认日语摘要，已有全局朗读选择和每 Bot 覆盖保留。旧来源不会迁移或重分配。
- 内存 SHA-256 指纹包含输入、用途、语言、服务身份/服务商/端点/模型、凭据变化、提示词版本、背景与风格；不把原文放进字典键。成功 900 秒，失败 15 秒，最多 64 条；相同并发请求共享任务，不同在途最多 3 个。播放复用同一无 Cookie/凭据存储的 ephemeral URLSession。缓存不落盘；原有“本条回报的已生成结果”持久化保持原契约，并不是将缓存字典写入 inbox。
- 简洁、决策汇报、自定义风格在声音与摘要设置；自定义最多 2000 字，超限/空自定义不可保存。只写收件箱目录旁 `content-style.json`，不为改风格重写 inbox 或正文文件。隔离运行使用该 PID 的临时目录。
- 没有引入 12 秒自动摘要、notice ledger、改名、旧 VibeBuddy 删除或 Antigravity 变更。AGENTS 未改。

## 来源核对

参考本机 VibeBuddy 三份原件，源提交与逐文件 SHA-256 记入 [port manifest](../../port-manifest.json)，MIT 许可沿用现有归属。

- [Qwen3.8-Flash 官方发布](https://www.alibabacloud.com/en/news/product/qwen38-flash-released-noi?_p_lc=1)：确认模型实际存在；本轮不做有凭据请求。
- [Gemini TTS 官方指南](https://ai.google.dev/gemini-api/docs/speech-generation)：确认 `gemini-3.8-flash-lite-tts`、Aoede 与日语；[Firebase 官方音色表](https://firebase.google.com/docs/ai-logic/generate-speech) 列 Aoede 为 female。
- [xAI 官方 TTS](https://docs.x.ai/developers/model-capabilities/audio/text-to-speech)：确认 Eve 与多语言 TTS；没有调用带凭据的 voices API，本轮不宣称账号可用或试听通过。
- [Qwen-Audio-TTS 官方 SDK](https://help.aliyun.com/en/model-studio/qwen-audio-tts-java-sdk)：确认 `instruction` 控制表达；代码保留原有音色/model 覆盖优先级。

## 验证

- 初轮测试暴露旧断言将消息序号当协议、并在断言失败后继续索引越界。已改为解码最后一条 JSON，逐项验证 `finalText`、仅摘要附带的 2000 字背景与独立表达偏好；未删除事实/上下文边界检查。
- 最终 `swift test`：276 项，268 通过、8 跳过、0 失败，详见 [测试摘要](test-results.txt)。跳过均为真实来源或可听音频的显式 opt-in，不计通过。`check-design.sh`、`git diff --check` 通过；最终 release 构建、ad-hoc 签名与严格验签成功。构建后的 LaunchServices 注销返回 -10814，包构建本身成功；验收退出后重试收尾成功（退出码 0）。
- 最终构建隔离 PID 33965：[48/48 通过、0 跳过](smoke-33965.json)，与下述风格 UI 检查互补；实例已退出。
- 隔离 PID 90879：[48/48 通过、0 跳过](smoke-90879.json)。CUA 实际看到三种风格、自定义空值不可保存；通过字段填写 17 字表达偏好后保存，切到通用再回来仍为自定义和原内容。首次连接表单显示千问 Qwen 3.8 / `qwen3.8-flash`，没有填写或提交凭据。实例已退出。
- 性能数据：20 个并发相同 fixture 请求只执行 1 次生成；TTL/64 条淘汰边界另有确定时钟回归。这是缓存调用数量验证，不是实际服务延迟或 CPU/RSS 改善。
- **真实 inbox 副本的 PR #82 前 main 与当前 main 各 5 分钟 CPU/RSS 测试仍待专项授权。本轮未读取真实数据，也没有 5 分钟 fixture 进程基准。** 实际摘要质量、服务账号可用性、日语人耳听感及长期内存负载仍未验证。
