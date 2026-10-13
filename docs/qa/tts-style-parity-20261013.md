# 摘要朗读发音功能对照 VibeBuddy（2026-10-13）

VibeBuddy 代码位置：`VibeBuddyKit/Sources/VibeBuddyKit/{VoiceStyle,SpeechSynthesis,QwenSpeechSynthesizer,GeminiSpeechSynthesizer,MiniMaxSpeechSynthesizer,DoubaoSpeechSynthesizer,VoiceCatalogData}.swift`，`VibeBuddyApp/Sources/{SummarySpeechSettingsView,PhoneReadAloudSettings}.swift`。

| 项目 | VibeBuddy | Sonori 改动前 | 本 PR 新增 | 测试 |
|---|---|---|---|---|
| 播报风格（标准/严肃/撒娇/慵懒） | 有，`VoiceStyle` | 无 | 照搬，含中/日/英人设；韩语按标准读 | `storedValuesParseLikeVibeBuddy`、`personasExistForZhJaEnOnly` |
| 风格专属音色（自动切换音色和模型） | MiniMax/豆包/千问，仅中文，千问仅北京区 | 无 | 同 VibeBuddy | `qwenInstructionAndStyledVoice`、`doubaoContextTextsIsAJSONString`、`minimaxGrokEdgeProsody` |
| Gemini 发音指令 | `speech_metadata.style` 注释 | 无 | 同 VibeBuddy | `geminiSpeechMetadataAnnotation` |
| 千问发音指令 | `instruction`（≤100 单位） | 无 | 同 VibeBuddy | `qwenInstructionAndStyledVoice` |
| 豆包发音指令 | `additions.context_texts`（JSON 字符串） | 无 | 同 VibeBuddy | `doubaoContextTextsIsAJSONString` |
| MiniMax 语速/音高 | 按风格调 speed/pitch | 固定 1/0 | 同 VibeBuddy（撒娇 1.05/+1，慵懒 0.9/−1） | `minimaxGrokEdgeProsody` |
| OpenAI 发音指令 | 未接（代码注释写明留空） | 无 | 新增 `instructions`（gpt-4o-mini-tts） | `openAIInstructions` |
| Grok 风格 | 无 Grok | 无 | 新增：按官方文档的 `speed`（0.7–1.5）随风格调整 | `minimaxGrokEdgeProsody` |
| Edge 风格 | 无 Edge | 无 | 新增：SSML `prosody` 的 rate/pitch 随风格调整 | `minimaxGrokEdgeProsody` |
| 摘要语气改写 | 摘要 prompt 加人设措辞 | 无 | 读摘要时按朗读语言追加；翻译、原文不受影响，且不写盘 | `testStyleWordingOnlyInSummaryPromptAndNeverStored`、`testStyleWordingFollowsSpokenLanguageAndProvider` |
| 风格试听句 | 按风格的专用试听句 | 通用试听句 | 同 VibeBuddy；系统声音仍用通用句 | `testStyleWordingFollowsSpokenLanguageAndProvider` |
| 语速/音量 | 无用户设置 | 数据有，抽屉里没有入口 | 说话者抽屉加「语速」「音量」滑块 | 手动 + 构建 |
| 语言提示（日语） | 千问 `language_hints`、MiniMax `language_boost`、豆包 `explicit_language` | 已有 | 保持 | `doubaoContextTextsIsAJSONString`、`minimaxGrokEdgeProsody` |
| 备用声音沿用风格 | — | 无 | Edge 备用声音继承风格 | `testEdgeFallbackKeepsStyle` |
| 每位说话者单独设置 | 每台手机一份 | 每位说话者一份音色 | 风格也按说话者保存（`VoiceProfile.style`，旧数据照常读取） | `testStyleWordingOnlyInSummaryPromptAndNeverStored` |
| 音色库 | Gemini 6、千问、豆包、MiniMax、OpenAI | 已包含 VibeBuddy 全部音色，另有 Gemini 30、Grok 28、Edge | 再加 4 个风格音色（千问 3.1 ×3、豆包知性女声） | `catalogCarriesPersonaVoicesAndVibeBuddySuperset` |
| 不支持风格时的提示 | 有 | — | 抽屉里提示「此声音服务不支持播报风格」 | 手动 |

## 真实试听（2026-10-13，Helios，播放到 Mac 当前输出）

`--style-audio-acceptance` 走真实合成路径，读每个风格的专用试听句，标准行用撒娇句平读作对照。10/10 通过，结果见 `tts-style-parity-acceptance.json`。

| 用例 | 实际音色 | 时长 s |
|---|---|---|
| Gemini 日语 标准 / 撒娇 / 慵懒（Leda） | Leda | 5.32 / 6.12 / 8.84 |
| Grok 日语 标准 / 撒娇 / 慵懒（eve） | eve | 5.81 / 5.28 / 7.56 |
| 千问 中文 撒娇 | anyuqing_v3.1 | 8.05 |
| MiniMax 中文 慵懒 | wumei_yujie | 10.4 |
| 豆包 中文 严肃 | zh_female_zhixingnv_uranus_bigtts | 5.06 |
| OpenAI 英语 严肃 | marin | 6.26 |

慵懒风格明显变慢（Gemini 8.84 s、Grok 7.56 s，标准约 5.3–5.8 s），说明风格确实影响了发音。音质的主观听感需要用户自己确认。
