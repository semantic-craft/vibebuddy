# UI v1 M3：播放与服务商验收

基线：`bcb6762`（M2 squash 合并）。范围依据已批准的 `SPEC-ui-v1.md` 第 3 节与第 8 节 M3。

## 范围与行为

- 设置 › 声音服务商：Edge、MiniMax、Gemini、OpenAI、Grok 占位、千问、豆包；DeepSeek 隐藏。Grok 适配器与韩语留给 M4。
- 每家独立钥匙串 service：`com.sonori.agentvoice.voice.<provider>`，account `api-key`。没有自动读取环境变量、VibeBuddy 或其他 App 凭据。测试全部注入内存凭据。
- 千问国内／国际设置只存非敏感路由；MiniMax 显示中国区。连接测试仅发送固定示例文本，保存 Key 和测试分开操作。
- 阵容卡片、声音侧栏、历史的声音设置均接通试听。未配 Key 的侧栏音色跳至服务商页；Edge 无需 Key。
- `VoiceProfile` 保存 provider、model、allowsFallback；队列冻结音色及备用授权。旧系统档案默认 `system`，备用默认关闭；M2 目录绑定迁入实际播放档案。
- `PlaybackController` 通过 `SpeechSynthesis.synthesizer` 和 `CompletionSpeechQueue` 串行处理云端播放；系统声音仍走 AVSpeech。语音生成后仍检查暂停／勿扰，跳过使迟到结果失效。
- 云端失败默认停止该条并保留原文。显式允许备用时，先尝试同语言 Edge，再尝试已安装的同语言系统声音；不会换到另一家收费服务商。历史记录实际 provider、voiceID、language 与备用原因，播放不改变已读状态。
- 原有 11800 字符正文限制保留；云端分块上限覆盖正文和标题，拒绝超限而不截断；单请求仍限制 180 字符和两路并发。

## 自动化验证

全部默认测试使用 stub，不读真实 Key、不调用真实服务。HTTP 适配器使用 stub URLProtocol；千问的 WebSocket 不支持 URLProtocol，使用独立的帧协议 stub。

- 六家服务商的请求格式、指定音色、鉴权隔离；HTTP 401／429 分级，千问国际路由与 run/continue/finish 帧，Edge SSML 与空用户 Key。
- 云端失败未授权不换声；授权后 Edge／系统备用；实际声音和未读状态；设备拒绝播放时不写虚假的实际声音。
- 生成途中勿扰、暂停／快速恢复、跳过后迟到结果；备用不改变 bot 原绑定。
- M1 原始 Codable 编码样本的全部既有字段递归对照；M2 原始 Codable 样本的目录绑定、同名跨账号身份、收藏、部门、已准备文本和队列 ID。
- 原有同名 bot 隔离、部门预设不撞声、历史收件箱、摘要及来源测试继续运行。

2026-10-12 初版结果（代码对应 `f91c64b37edb31f534df2a7dc7aca1af20c03e75`，在提交前构建和验证）：

- `swift build` 通过。
- `swift test`：112 项，104 通过、8 项既有 opt-in 跳过、0 失败（Core 40，App 29，Audio 42，UI 1）。
- `bash scripts/build-app.sh` release 构建及 ad-hoc 签名校验通过，产物仅位于工作区 `dist/`。
- 隔离 `--ui-smoke-test` 的 18 项原生检查全通过：菜单栏、窗口／Dock 生命周期、快捷键、胶囊不抢焦点、勿扰隐藏。验收进程已退出。
- `git diff --check` 通过。

## 本机免 Key 验收

使用 `bash scripts/build-app.sh` 构建工作区内 app bundle，不安装。运行：

```sh
dist/Sonori.app/Contents/MacOS/Sonori --edge-audio-smoke
```

此入口使用独立临时收件箱、空的 `MemoryVoiceCredentials`，关闭所有来源监控；只向 Edge 发送固定示例“这是免 Key 声音试听。阵容和历史收件箱已保留。”。不读取真实收件箱、Key 或其他 App 配置。初版完成后写临时目录的 `sonori-m3-edge-acceptance.json` 并退出（三次运行共用文件名，未保留三份独立产物）。本次修复后改为 `sonori-m3-edge-acceptance-<runID>.json`，包含运行 ID、开始时间和可执行文件 SHA256，避免覆盖后续验收证据。常规 `swift test` 不执行此真实服务验收。

初版可执行文件 `dist/Sonori.app/Contents/MacOS/Sonori` 的 SHA256 为 `d8faf072c420beec97f8b01c769aad96a93a29807efe5c53dc8c66f5196947eb`，对应上述 `f91c64b` 代码。本次审阅没有重建 release 产物或重跑真实服务；这些原生结果不代表修复版本的新一轮原生验收。

2026-10-12 在本机运行三次（第二、三次按用户要求重播），均记录：

```json
{"actualProvider":"edgeTTS","keyStorage":"empty-memory","playback":"played","provider":"edgeTTS","unreadPreserved":true,"userListening":"unverified"}
```

程序完成实际音频播放，历史记录 Edge、未读状态保留，未触发系统备用。第三次播放后，用户明确回复“听到了”，人耳可听验收已确认；未额外推断音质评分。程序 JSON 的 userListening 字段只反映自动化证据，用户确认记录在此。三次隔离进程均自行退出。

## 数据与回退边界

持久化 schema 升为 3，沿用 `inbox-v1.json` 文件名，原子迁移 schema 1／2。保留正文、摘要、阅读状态、身份与冻结任务；中断队列仍需手动恢复。M2 程序会拒绝 schema 3；降级程序前需要恢复升级前的数据副本，不能把代码回退当作数据降级。

钥匙串真实读写和收费服务商真机调用未执行；只验证命名、内存凭据行为和网络 stub。M4–M6 功能未实现。

## PR #4 审阅修复与复验

检查范围：`bcb6762..dbe0f04`；修复代码与测试提交：`0d0410c`。2026-10-12 对该代码运行 `swift build` 和 `swift test`：构建通过；119 项测试中 111 通过、8 项既有 opt-in 跳过、0 失败（Core 40，App 36，Audio 42，UI 1）。`git diff --check` 通过。

- **规范审阅：** 补充代码提交与原生二进制身份；后续 Edge 验收使用唯一文件名并记录二进制哈希。此前的三次试听和用户确认按原始证据保留，不补造独立日志。
- **需求审阅：** 修复云端试听暂停后自动恢复、生成途中暂停无效，以及队列原本暂停时按钮不能暂停试听的问题；菜单栏与历史页显示实际试听暂停状态。系统备用也等待显式恢复。
- **需求审阅：** 修复更换 Key、断开服务商或改变千问区域后，旧请求的成功／失败覆盖当前连接状态的问题；按服务商配置版本丢弃过期状态写入。
- **备用审计补强：** 实际声音原已持久化；现在另外持久化备用原因 `voiceFallback`，与最终播放错误分开显示。重启或音频解码失败不再丢失备用原因，重新入队清理上一轮记录。
- **迁移与范围：** schema 1 的原系统声音保持不变；M2 显式选定的目录音色迁入播放档案，保留冻结队列。增加迁移文件重开后的幂等性断言。未扩展至 M4–M6，阵容及历史收件箱保留。

新增 7 个回归测试覆盖：试听暂停、生成中暂停、队列初始暂停、暂停时系统备用等待、跳过后下一位同名 bot 独立播放、旧服务商响应隔离、备用原因在中断／失败后保留。暂停、过期状态和备用原因用例先复现失败再通过；既有菜单栏试听测试同步改为第一次点击即暂停。默认失败不换声及现有历史、未读、同名身份、部门预设测试继续通过。

本次仅使用临时数据与 stub／内存凭据，没有读取真实 Key、调用真实声音服务或安装软件。日志位于本机临时文件 `/tmp/sonori-m3-review-build.log`、`/tmp/sonori-m3-review-all.log`；临时日志不作为仓库长期附件。
