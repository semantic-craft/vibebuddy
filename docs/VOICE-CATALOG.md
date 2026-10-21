# Voice catalog sources

The bundled catalog is maintained in `Sources/SonoriAudio/VoiceCatalogData.swift`.
Use that file for the current entries and language metadata; this document does not maintain a second copy of vendor counts or past listening results. Provider acceptance belongs in the relevant PR.

| Provider | Reference |
|---|---|
| Grok (xAI) | [Text to speech](https://docs.x.ai/developers/model-capabilities/audio/text-to-speech) |
| Gemini | [Speech generation](https://ai.google.dev/gemini-api/docs/speech-generation), [Chirp 3 HD voice metadata](https://cloud.google.com/text-to-speech/docs/chirp3-hd) |
| MiniMax | [System voice IDs](https://platform.minimax.cn/docs/faq/system-voice-id) |
| Qwen (DashScope) | [Voice list](https://help.aliyun.com/zh/model-studio/qwen-audio-tts-voice-list) |
| Doubao (Volcengine) | Volcengine 豆包语音 voice list; bundled entries are in the catalog above |
| Xiaomi MiMo | [Speech synthesis](https://mimo.mi.com/docs/en-US/quick-start/usage-guide/audio/speech-synthesis-v2.5), [TTS API](https://mimo.mi.com/docs/en-US/api/audio/tts) |

These are maintenance references, not a claim that every upstream feature is implemented. Check the provider adapter and catalog before changing supported voices or models.

## Development credentials

The opt-in local build from `scripts/build-development-app.sh` loads these variables through its approved direnv project. Imported values stay in memory. Ordinary release builds use Sonori’s own Keychain; isolated QA and test hosts use in-memory substitutes. See [INSTALL](INSTALL.md) for the separate build and launch paths.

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
