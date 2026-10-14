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

```sh
bash scripts/build-app.sh && dist/Sonori.app/Contents/MacOS/Sonori --listen-samples docs/qa/grok-edge-listening-samples.txt | tail -1 | xargs open
```

- `--listen-samples <文件>`（`ListenSamples.swift`）：文件里每个非空行，用 Grok（`eve`，中文）和 Edge（`zh-CN-XiaoxiaoNeural`）各合成一遍，存为 `$TMPDIR/sonori-listen-<run>/{grok,edge}-N.mp3`，同目录下写 `result.json`，最后用 Finder 打开这个目录。它在隔离的临时收件箱里运行，不播放、不写真实收件箱、不改设置。
- Grok 的 key 读 Sonori 自己的钥匙串条目 `com.sonori.agentvoice.voice.grok`；没有 key 时跳过 Grok 那几行，Edge 照常合成。ad-hoc 签名的构建读钥匙串时，系统可能会弹窗询问。
- 运行这个参数，就表示同意把样句发给 xAI 和微软 Edge，所以不会再弹 Edge 的首次确认框。会产生真实计费：5 句约 200 字，按 Grok $15/百万字符算不到 $0.01。
