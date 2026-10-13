# 摘要服务：千问 Qwen 3.8（中国区）（2026-10-13）

## 对照 VibeBuddy

`~/Projects/iOS-vibebuddy/VibeBuddyMac/Sources/VibeBuddyMacCore/CompletionSummaryHTTP.swift`（`case .qwen`）与 `CompletionSummaryConfiguration.swift`：

| 项 | VibeBuddy | Sonori（本次后） |
|---|---|---|
| 接口 | DashScope OpenAI 兼容模式 `https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions`（中国区；国际区 `dashscope-intl`，有工作空间时用 `<ws>.cn-beijing.maas.aliyuncs.com`） | 同一中国区地址 |
| 模型 | `qwen3.8-flash` | `qwen3.8-flash` |
| 请求 | `stream:false`、`enable_thinking:false`、`max_tokens` 2400（通知 512） | `stream:false`、`enable_thinking:false`、`max_tokens:2400` |
| 密钥 | 与千问语音共用同一把 DashScope key | 千问语音的钥匙串密钥可直接沿用（连接表单密钥留空时） |

国际区和工作空间这次没有接入，用户要求的是中国区。

## 验证

- `testQwen38ChinaRequestMatchesVibeBuddy`：检查请求地址、模型、`enable_thinking:false`、`max_tokens`，并确认自定义地址不会附带千问专有字段。
- 真实调用（2026-10-13 20:55 UTC+8）：用 `--summary-acceptance qwen` 运行一个独立数据目录的实例，读 Sonori 钥匙串里的千问语音密钥，1.9 秒返回中文摘要，结果见 [summary-qwen38-cn-acceptance.json](summary-qwen38-cn-acceptance.json)。验收没有改动用户当前的摘要配置（仍是 Gemini）。
