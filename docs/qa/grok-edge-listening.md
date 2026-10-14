# Grok 与 Edge 试听说明

来源：#95 决定不接入 Fish Audio，改用已经接好的 Grok TTS，Edge 继续作兜底。本页只准备试听材料，尚未运行，也没有人耳结论。

## 固定样句（中文夹英文术语和数字）

1. 这一轮的 PR #96 已经合并，`swift test` 共 212 项都通过了，您有空时可以慢慢看。
2. Grok TTS 的接入保持原样，只补了 3 条说明，Edge 仍然作兜底，不需要额外配置。
3. 有一个小地方还想请您留意：CI 里 1 个 job 超时了约 45 秒，重跑之后已经恢复正常。
4. 摘要这边，Qwen 为主、Gemini 为辅，今天一共播报了 27 条，平均每条大约 150 字。
5. 剩下的真机验收，就等您方便的时候，在 Helios 上听一听再说。

语气要求：平稳含蓄，不夸张，不催促。

## 试听命令（Helios，仓库根目录，非 login shell）

现有入口里没有能读自定义文本的 CLI。两个已有的 opt-in 验收参数都用内置的固定短句（见 `GrokAudioAcceptance.swift`、`EdgeAudioAcceptance.swift`），并且都在隔离的临时收件箱里播放，结果 JSON 写到 `$TMPDIR`：

```sh
bash scripts/build-app.sh && dist/Sonori.app/Contents/MacOS/Sonori --edge-audio-smoke; bash scripts/run-development.sh --grok-audio-smoke; ls -t "$TMPDIR"/sonori-*acceptance-*.json | head -2
```

- Edge 不需要 key。首次发送前会弹出确认框，需要点同意。
- Grok 冒烟走开发包：`XAI_API_KEY` 只从 direnv 读，**不会回退到钥匙串**（`DevelopmentEnvironment.swift`）。如果项目没有配置 direnv，这条命令会报缺少 key。正式包里的 Grok 读的是钥匙串条目 `com.sonori.agentvoice.voice.grok`。

### 读上面样句的最轻做法（尚未实现）

仿照 `StyleAudioAcceptance` 加一个 opt-in 参数 `--listen-samples <文本文件>`：每行一句，分别用 `SpeechSynthesis.synthesizer` 调 `.grok`（音色 `eve`，`zh`）和 `.edgeTTS`（`zh-CN-XiaoxiaoNeural`）合成，Grok 的 key 走现有的 `KeychainVoiceCredentials`，输出到 `$TMPDIR/sonori-listen-<run>/{grok,edge}-N.mp3`，不写收件箱，也不改设置。实现以后的命令是：

```sh
dist/Sonori.app/Contents/MacOS/Sonori --listen-samples docs/qa/grok-edge-listening-samples.txt
```

这个参数要另开 PR，并在 macOS 上构建通过之后才能用。
