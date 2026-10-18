# Voice catalog sources

The catalog in `Sources/SonoriAudio/VoiceCatalogData.swift` is plain data copied from each vendor's docs.
`gender` is set only when the vendor (or the vendor's sibling product that uses the same voice names) documents it. Otherwise it is nil.
Checked 2026-10-13.

| Provider | Voices in catalog | Language | Gender | Source |
|---|---|---|---|---|
| Grok (xAI) | 28 built-in | all multilingual (20 listed languages incl. ja) | not documented | https://docs.x.ai/developers/model-capabilities/audio/text-to-speech |
| Gemini | all 30 prebuilt studio voices | multilingual (130+ incl. Japanese) | from Chirp 3 HD table (same names) | https://ai.google.dev/gemini-api/docs/speech-generation · https://cloud.google.com/text-to-speech/docs/chirp3-hd |
| MiniMax | curated system voices incl. Japanese_* | per voice | from voice ID | https://platform.minimax.cn/docs/faq/system-voice-id |
| Qwen (DashScope) | curated; ja (qwen-audio-3.1-tts-flash multilingual): longanhuan / longanlingxin / longanfengyue (F), xunanchuan (M) — all three F verified with a ja sample 2026-10-13 | per voice | documented | https://help.aliyun.com/zh/model-studio/qwen-audio-tts-voice-list |
| Doubao (Volcengine) | 2.0 (uranus) voices, ja via additionalLanguages | per voice | from voice ID | Volcengine 豆包语音 voice list |
| Xiaomi MiMo | 8 built-ins: 冰糖/茉莉 (zh F), 苏打/白桦 (zh M), Mia/Chloe (en F), Milo/Dean (en M). No Japanese preset is offered | zh / en | documented | https://mimo.mi.com/docs/en-US/quick-start/usage-guide/audio/speech-synthesis-v2.5 · https://mimo.mi.com/docs/en-US/api/audio/tts |

Gemini also offers an Extended Voice Library (`GET /v1beta/voices`, which can be filtered by language and gender), plus voice design and voice replication. Those are account-specific, so Sonori keeps custom voice IDs editable instead of copying them into the catalog.

## Development credentials

A development build reads these variables through direnv. They are kept in memory only and never written.

| Provider | Variable |
|---|---|
| Grok | `XAI_API_KEY` (strict, no Keychain fallback) |
| Gemini | `GEMINI_API_KEY` |
| MiniMax | `MINIMAX_API_KEY` |
| Qwen | `DASHSCOPE_API_KEY` |
| Doubao | `DOUBAO_API_KEY` |
| OpenAI | `OPENAI_API_KEY` |
| Xiaomi MiMo | `MIMO_API_KEY` |

For every provider except Grok, an empty variable falls back to the Keychain.

MiMo uses `mimo-v2.5-tts` at `POST /v1/chat/completions`, with the spoken text in an assistant message and an explicit MP3 voice. Only completed base64 audio is accepted; voice cloning/design and automatic text rewriting are not enabled. See [live provider acceptance](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/providers-live-20261013.md) for API results and the remaining local configuration boundary.
