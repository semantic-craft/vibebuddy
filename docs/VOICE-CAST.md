# 日语声音分配（2026-10-13，Gemini 重排）

原则：优先 Gemini 与 Grok 的日语女声，避免 Apple 系统声音；每位长期说话者、每个平台默认的音色互不重复。
下表中的每个音色都已用真实密钥合成过一段日语样句（约 3 秒），音频生成且可正常播放。
密钥只存在 Keychain（`com.sonori.agentvoice.voice.<provider>`），从 1Password 一次性读入，从未打印或提交。

## 长期说话者

| 说话者 | 平台 | 提供方 | 音色 |
|---|---|---|---|
| 亚里士多德 | Grok Bot | Grok | ara |
| Yobiru grok@grok-bot-box | Yobiru | Gemini | Leda |
| 图灵 | Grok Bot | Gemini | Aoede |
| 代达罗斯 | Grok Bot | Gemini | Despina |
| 培根 | Grok Bot | Gemini | Sulafat |
| 塞涅卡 | Grok Bot | Gemini | Achernar |
| 卡利马科斯 | Grok Bot | Gemini | Callirrhoe |
| 苏格拉底 | Grok Bot | Gemini | Vindemiatrix |
| 伊里斯 | Grok Bot | Gemini | Zephyr |
| 谟涅摩叙涅 | Grok Bot | Gemini | Autonoe |
| 黑格尔 | Grok Bot | Gemini | Erinome |
| 克利奥 | Grok Bot | Gemini | Laomedeia |
| 阿里阿德涅 | Grok Bot | Gemini | Gacrux |
| 赫斯提亚 | Grok Bot | Gemini | Pulcherrima |
| 西塞罗 | Grok Bot | MiniMax | Japanese_DependableWoman |
| 维特根斯坦 | Grok Bot | Doubao | zh_female_linjianvhai_uranus_bigtts（日语） |

Grok Bot 的 14 位队友通过 平台 › Grok Bot › 确认账号… 逐个接收，之后已重新关闭手动发现。

## 会话平台默认

| 平台 | 提供方 | 音色 |
|---|---|---|
| Codex | Grok | eve |
| Grok Bot | Gemini | Kore |
| Cursor | MiniMax | Japanese_KindLady |
| Antigravity | MiniMax | Japanese_CalmLady |

Gemini 一共只有 14 个女声，全部已经用上，所以剩下的位置分给 MiniMax 和 Doubao。现在没有任何 Apple 声音。

## 限制

- Qwen 的密钥已经放进 Keychain，但还没有真正合成验证过（它走 WebSocket，探测脚本没覆盖），所以本轮没有分配 Qwen 音色。
- MiMo 没有日语音色，没有接入（见 VOICE-CATALOG.md）。
- 开发版每次重建后签名会变，Keychain 可能需要重新点一次“允许”。
