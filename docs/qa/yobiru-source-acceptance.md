# 多来源与 Yobiru 接入验收（2026-10-12）

本轮用户允许虚拟生成回报。模拟来源全部位于临时目录，未注入或改写 Antigravity、Bot 或 Yobiru 原始记录。并行图标、原型、调研和 Edge TTS 工作保留；本轮提交只包含来源接入、测试和以下证据。

## 结果分层

| 层次 | 证据与边界 |
|---|---|
| 构建 | Release 构建、ad-hoc 签名验证通过；日志 `logs/yobiru-app-build.txt`。构建包含当时工作区的并行改动，不代表这些改动全部由本轮实现。 |
| 默认测试 | 当前工作区 65 项通过、7 项 opt-in 跳过、0 失败（XCTest 33 项中 7 跳过，Swift Testing 39 项）。包含并行 Edge TTS 单测；日志 `logs/yobiru-default-tests.txt`。 |
| 模拟入箱 | Antigravity SQLite+全文、Bot 原生缓存结构、Yobiru receipt 经实际 AppModel 轮询；首次 3 条静默，新增 3 条排队，原样重送无新增，重启队列恢复，再离线新增 3 条静默。未使用静音 WAV。 |
| 模拟实际播放 | opt-in 原生系统语音测试通过，3 条分别按档案声音播放，原生 didFinish=3；不同身份音色保留，播放不标为已读。日志 `logs/synthetic-source-audio.txt`。 |
| 真实 Bot 新回报 | `t760s2938`、`t760s2939` 自然到达现有缓存，正文逐条与原生记录一致，仅一份入箱，约 5.5/3.2 秒入箱，Tingting 播放完成，仍未读。只存正文哈希和状态，见 `logs/bot-live-delivery.json`。后来更多真实回报进入队列。 |
| 真实 Bot 去重 | 真实缓存 122 条重复读取、隔离收件箱重启后再次 receive，全无新增/排队，源文件字节不变。是消费端重处理验收，未主动令远端重复投递。日志 `logs/bot-real-retry.txt`。 |
| 真实 Antigravity | 现有 1 条历史终态仍正常；本轮没有自然新增终态。新增/播报闭环证据为模拟，真实新事件待验收。 |
| Yobiru 真实读取 | 已认证本机 receiver 的 6 条既有 receipt 只读解析通过；UI 确认 grok 主机身份并接入，6 条静默入箱。日志 `logs/yobiru-real-receipts.txt`。无新跨机发送，不能宣称跨机实时播报通过。 |
| 安装与重启 | 更新 `~/Applications/Sonori.app`，真实待播 4 条的 job IDs、音色快照完全保留；重启暂停，离线又补收 2 条但不自动排队。点击继续后原生 UI 显示 Tingting 播放中。见 `logs/yobiru-installed-recovery.json`。 |
| 用户听音 | 未确认，不由 didFinish 代替。 |
| 云端音频生成 | 本轮未验证；本次实际播放使用 macOS 系统语音，未使用供应商凭据。 |
| 发布 | 本机 ad-hoc 安装；无 Developer ID、公证、公开发布或远端推送。 |

## Yobiru 范围与限制

- 选择已部署 receiver 的 `inbox/*.json`，原生确认界面展示认证主机与 from_agent；以接收目录、认证主机、from_agent 绑定声音。昵称不参与身份键，同名不同主机不会混用声音。
- 只读本地受信任 receiver 的 receipt；核对 `envelope.from == received.peer.node`、known 接收 agent、原生 ID 与文件名、有效提醒策略及文本格式。from_agent 是发送方自选名称，不宣称额外认证；没有 receiver 时不代办安装或远端配对。
- 当前支持 text / task-result 的文本 envelope，不取附件、不执行消息、不发送、不 ack、不改变现有 receiver、access policy 或唤醒配置。历史认证收件不等于当前网络配对重验。
- 只有 `effective=now`、未 ack、接收时间在 30 秒内，且 Sonori 自动播放/勿扰允许，才自动入队。batch、none、首次/重启/睡眠/失联后补收静默；可手动选择朗读。重送后策略变化不触发第二次自动播放。
- 绑定后原始 seed 被正常保留期清理，仍监听同一目录同一身份；未知身份和不支持的 receipt 不自动建档。解析失败不会执行任何内容。
- 验证发现 Foundation 枚举目录与所选 URL 的尾斜线表示不同，已规范化身份的目录部分，避免同一接收目录得到不同声音身份。

SON-04 / SON-05 仍为 in-progress：保留真实 Antigravity 新事件、Yobiru 新跨机投递、用户听音及 Antigravity 桌面来源等未完成项。
