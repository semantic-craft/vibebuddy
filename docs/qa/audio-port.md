# Sonori 声音移植验收 — 2026-10-12

## 交付

独立 Swift 6 / macOS 14+ package，SonoriAudio 与 SonoriUI 两个库；没有 VibeBuddy checkout 依赖，没有安装或替换旧 App。VibeBuddy 工作区在开始与交付检查时均为空 diff。

源版本和文件校验见 [移植 manifest](../port-manifest.json)。本次 Package.swift、Sources 与 Tests 的相对路径和内容 SHA-256：`60f2b2f502e89b1fb950101ad698ca71b688469773100386ba53863461e0c82c`（逐路径排序，路径 NUL 内容 NUL）。

## 已执行

- `swift build --package-path /Users/xianweizhang/Projects/sonori`：成功，含 SonoriUI。[构建日志](logs/audio-ui-build.txt)
- `swift test --package-path /Users/xianweizhang/Projects/sonori`：19 项成功，18 项音频逻辑/解码/队列，1 项原生音频管线。[测试日志](logs/audio-ui-tests.txt)
- 原生管线使用本地生成的 PCM 静音 WAV，经 AVAudioPlayer 完成两个 agent 配置的顺序播放、暂停后恢复和使用新配置重播。没有真实服务请求或凭据读取；证明配置隔离和平台播放完成，不证明不同音色的听感。
- 来源哈希逐项匹配；本地 Markdown 链接、包边界与旧配置引用检查。

## 尚未验证

真实供应商当前协议/模型/音色可用性、实际声音听感、VoicePicker 的原生窗口交互、真实 agent 回报、Yobiru、持久档案/收件箱、完整产品界面、签名公证与安装。代码移植完成不等于完整 App 或公开发行完成。

## 下一步

SON-02 持久身份与声音档案，再按依赖实施收件箱和来源接入；原生窗口与长全文播放分别见 SON-06/07。保留 VibeBuddy 原项目不动。

## 后续进展

原移植批次证据保留；2026-10-12 的身份、收件箱、App 和系统声音实现见 [本机闭环验收](native-app-loop.md)。
