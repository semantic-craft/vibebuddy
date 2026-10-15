# Grok 全来源实际播报验收（2026-10-15）

用户授权通过 computer use 配置全套 Grok 音色、清空指定 10 条待播但保留历史，并查清 OpenCode 收件和重启配置变化；其他未提交改动不动。本轮没有发布、安装或替换 Sonori。

## 受验产物

- 已安装 `~/Applications/Sonori.app`，0.4.1 (5)。
- 二进制 SHA-256：`53b6cfffa1b1d001bf1605d555713e030a2a2ece56b19de75202740990ffddbb`。
- 原生 UI 通过 computer use 操作；CLI 使用现有安装和独立临时工作目录，只请求输出固定标记，不读写项目文件。
- [结构化证据](evidence.json)只保留本轮受控文本、回报身份哈希、实际声音和检查结果；不保存密钥、其他回报正文或原始 CLI 启动日志。日期为北京时间；回报时间字段沿用存储的 Foundation reference date 秒数。

## 配置和队列

九个平台默认声音均为 Grok，禁用备用：Antigravity Altair、Codex Ara、Cursor Helix、DeepSeek Harness Eve、Grok Bot Ara、Grok Build Rex、OpenCode Leo、Yobiru Sal、ZCode Ara。既有说话者独立覆盖继续生效，例如 Codex Eve、Cursor Atlas、Yobiru Aurora。21 位既有活跃说话者的有效声音已在界面核对；OpenCode 新收件后成为第 22 位。Grok Build 仅在受控测试期间临时启用，完成后恢复停用。

已有 Gemini 摘要服务保留。“全套 Grok 音色”不等于把文字摘要也切换成 Grok。亚里士多德保留日语摘要／朗读，其余按原设置；没有删除其他服务商凭据。

清空前即刻记录队列及历史 ID；操作后队列从 10 变为 0，历史前后均为 2,000 条，原历史 ID 缺失数为 0。清空仅取消排队，不删除历史。后续新收件仍受既有 2,000 条保留上限影响，因此不把数小时后的历史集合差异归因于清空。此检查证明身份保留，不声称做了全部正文的前后逐字哈希比较。

## 真实正文链路

以下均为本轮新生成的受控回报，`isLiveReceipt=true`、`tier=milestone`、`playback=played`，`actualVoice.provider=grok`，未用备用声音。连接测试、试听和提示音不计入此表。

| 来源 | 真实入口 | 标记后缀 | 实际声音／语言 | 结果 |
| --- | --- | --- | --- | --- |
| OpenCode | 2.0.28 CLI → V2 插件 | `OPENCODE-REPAIRED` | Leo / 中文 | 完成正文播放 |
| DeepSeek Harness | headless 原生会话 → Hook | `DSH-PLAY` | Eve / 中文 | 完成正文播放 |
| Codex | 原生 CLI 恢复本轮专用会话 | `CODEX-PLAY` | Eve / 中文 | Gemini 摘要后完成播放；摘要保真问题另记 |
| Antigravity | CLI plan 模式恢复专用会话 | `AGY-PLAY` | Altair / 中文 | 完成正文播放 |
| Cursor | CLI ask 模式恢复专用会话 | `CURSOR-PLAY` | Atlas / 中文 | 完成正文播放；时间戳问题另记 |
| ZCode | 原生客户端专用测试会话 | `ZCODE-COMPLETE-2318` | Ara / 中文 | 独立回报完整播放 |
| Grok Bot | 原生客户端亚里士多德会话 | `GROKBOT-2314` | Ara / 日语 | 中文输入 → Gemini 日语摘要 → Grok 日语正文完成 |
| Yobiru | Grok Bot 所在机器 → 本机原生接收器 | `YOBIRU-DIRECT-2317` | Aurora / 中文 | 跨机新消息接收并完成正文播放 |
| Grok Build | 原生 CLI 默认会话，发现后恢复会话 | `GROKBUILD-PLAY` | Rex / 中文 | 临时启用时完成正文播放，随后恢复停用 |

Yobiru 普通消息 ID 为 `318371ef9eddccbd`，`automaticEligible=true`。先前 tracked request `bfca3470e1dfda30` 仅获得 received 回执，未及时唤醒对端；随后通过 Grok Bot 原生 UI 请求一次普通 `kind=text / wake=now` 测试消息。不能用前一个请求的送达或迟到结果冒充 Sonori 播放成功；表中采用后一条真实消息。

Grok Build 首次发现的默认会话只补收历史，恢复专用会话后的新回报才记作实时正文成功；不拿首次历史收件冒充实时链路。未测试每个 Grok 音色的听感，未开启已退役的 Claude 或 Gemini CLI 来源。

## 播放操作和重启

- ZCode `ZCODE-PLAY-FINAL` 首次正文播放完成后，在历史页使用“再次朗读”，观察到“正在生成语音 · grok”及“播放中 · ara”。
- 在该正文播放中暂停：UI 显示“已暂停”，存储 `paused=true`，该回报仍为 `playing`；恢复后跳过当前项，回报最终为 `skipped`，历史仍存在。重播覆盖同一回报的最终播放状态，因此另发 `ZCODE-COMPLETE-2318` 保存独立的完整 `played` 证据。
- 两次正常终止并重开实际安装包。最初菜单 AX 元素失效、截图不可用，经重启恢复；没有把失败点击当成清空成功。
- 新一轮比较记录完整来源配置。最初整段 JSON 哈希不同的原因是 `hookEnabledSources` 两项排列交换；源码将该字段声明为 `Set<String>`。仅对四个声明为集合的来源字段排序后，配置含义一致；九个平台 defaults 逐项完全相同。不存在据此判定的配置丢失，无需迁移或重写设置。
- 此重启比较先于 Grok Build 临时开关测试。之后通过 UI 开启再关闭，会将“从未 opt-in”变为“显式停用”，这是本轮已知操作；两者最终都不扫描／接收，不冒称最终 JSON 与测试前逐字相同。
- 重启后本轮既有受控回报全部仍在，ID 唯一，原清空的 10 个队列项没有恢复。
- Sonori 退出期间由真实 Codex CLI 生成 `CODEX-OFFLINE`；重开后回报仅补进历史：`isLiveReceipt=false`、`playback=unplayed`、无 actualVoice。此结果是 App 离线补收，不是物理断网／恢复测试。

## OpenCode 修复

当前 OpenCode 为 2.0.28；Sonori 界面启用该来源不等于上游已安装完成事件插件。修复前专用 CLI 已返回测试正文，但没有 Sonori 收件，且 `~/.config/opencode/plugins/sonori.js` 不存在。

使用仓库已有安装器，精确指定 `install --agents opencode --opencode-major 2`。只接好 Sonori 自有 V2 插件，不安装依赖、不改 Codex/Cursor 配置，不读取或打印 token 内容。插件字节与仓库 V2 版本一致。随后同一 OpenCode 专用会话生成独有新标记，收到 milestone 并以 Leo 完整播放，形成运行配置修复前后的证据。

## 发现与未验边界

- Gemini 将“这是一条真实音色测试回报，验证接收和播放，不代表人工听感已经通过”概括成“已完成……成功验证……”。输入没有报告成功事实；不能因为测试最终确实播放成功就接受摘要擅自升级状态。
- Cursor 新答复无可解析时间戳时回退到转录文件创建时间，导致新标记显示旧会话时间。独有新标记及现场 CLI 结果证明是本轮生成，旧 `occurredAt` 本身不证明旧回报重放。修复验证与当前安装产物分开记录。
- Grok Build 使用 CLI 支持的自定义 UUIDv4 会话时，两次模型输出正确、来源也已连接，却没有保留下测试回报；适配器对非 UUIDv7 回退为 1970 年，与保留策略冲突。默认 UUIDv7 会话成功不掩盖此失败，时间修复需包含该回归。
- #9 仍未完成：至少两名 bot 的用户听感确认、真正断网与恢复不误播、VoiceOver 全程实际读出、完整纯键盘流程、系统字号／增强对比度／减弱动态效果、切换 Space、注销后登录项启动及陌生用户独立安装等，没有被本轮局部成功替代。
- 本轮没有验证 MiMo ASR 402 或其他供应商遗留能力；它们不属于本轮 Grok 声音实播结果。
- 不关闭 #9，不因这些证据自动发布新版或归档仍承载未完成验收的对话。

## 集成修复验证

受验代码为 `b325d52`，之后仅整理文档与证据；[源码哈希](source-sha256.txt)和[打包二进制哈希](artifact-sha256.txt)绑定这次验证，与上文实际安装包分别记录。

- [swift build](build.txt) 通过；[swift test](tests.txt) 合计 378 项通过、10 项既有 opt-in 检查跳过、0 失败。缺失时间、保留／重启／去重、最新回报和轮询窗口的先失败后通过日志见[时间回归](../e2e-cursor-time-20261015/README.md)，摘要请求契约见[摘要回归](../summary-faithfulness-20261015.md)。
- [打包](package.txt)完成 release 编译、ad-hoc 签名和严格验签。`lsregister -u` 返回 -10814，脚本报告清理警告；后续针对本轮产物的注册检查确认无残留，未隐藏此警告。
- [隔离原生启动](native-launch.txt)使用进程独立偏好、临时收件箱与内存凭据；[原生报告](native-smoke.json) PID 47260，46 项全部通过，无跳过。这不代表真实服务调用或完整辅助功能人工验收。
- [清理结果](cleanup.json)确认本轮 QA 进程退出、临时 App 已移除、QA 与生成包路径未注册；原安装 Sonori 仍在运行。没有安装或替换新代码。
- 规范与需求两轴独立审阅覆盖 `9c2f367...b325d52`，轮询衔接修复后均无新增发现。其他七个受保护工作区的已跟踪差异哈希与未跟踪文件名清单哈希保持原值；不声称比较了未跟踪文件内容。

修复后的提示尚未调用真实 Gemini 复验，未知时间修复尚未在安装包上重跑真实来源；当前完整实播证据属于原安装包。降级旧二进制对新未知时间记录的保留行为未验，旧版可能按零时间清理这些记录。发布和 #9 全项验收继续等待未覆盖项目。
