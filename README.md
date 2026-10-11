# Sonori

**Sonori Agent Voice** — Voices for Your Agents.

为不同智能体指定声音，接收并播报回报。独立于 VibeBuddy，保留来源许可。

- [Spec](docs/planning/backlog/voice-app/PRD.md)
- [Tickets](docs/planning/backlog/README.md)
- [代码移植记录](docs/PORTING.md)
- [验证状态](docs/qa/audio-port.md)

当前交付是可独立构建的声音底座与产品规格，尚不是可安装的完整 App。真实回报接入、主窗口、持久收件箱和分发见 tickets。

```sh
swift build
swift test
```

构建和默认测试不加载凭据、不调用真实供应商、不启动 VibeBuddy。语音 API 的可用性需另行真实验收。
