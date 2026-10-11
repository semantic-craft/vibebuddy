# Sonori 新回报与来源接入验收 — 2026-10-12

本轮从 `b7117a6` 干净工作区继续，分支 `codex/native-app-loop`。已完成用户要求的上一条真实回报核验、恢复播放、专属音色重播和原生重启恢复，并继续实现 Antigravity CLI 与 Bot 客户端缓存接入。没有改动 VibeBuddy 工作区或已安装 App。

## Codex 新回报闭环

上一条本对话回报的原生事件 ID 为 `01a12cd9-ffb5-7203-a64a-32fe338e4fa6`，422 字符。自动轮询已使其在原 App 中成为第 7 条回报并入队一次；核验前没有手动导入、入队或修改数据库。队列处于上一轮保留的暂停状态。

1. 原生窗口显示“收到 1 条新回报”、未读、排队；点击继续后使用档案中的 Tingting 播放。
2. 播放结束变为已播，仍未读，待播归零；退出并重新打开，仍有 7 条回报且不重复入队。
3. 为当前会话通过声音面板指定 Reed · zh-CN，再手动重播同一真实回报；界面显示实际声音 Reed，并完成播放。另一个会话保留 Tingting，没有串改。
4. 更新安装版后再次重启，Reed 档案、实际声音记录、已播和未读状态仍保留。

原生 `task_complete.last_agent_message` 与持久收件箱正文逐字匹配，正文只在本机比较，不写入仓库日志。见 [回报哈希及状态](logs/codex-live-receipt.json)、[多来源落盘状态](logs/source-inbox-recovery.json)。

这证明真实新回报自动入箱/入队和恢复后的真实播放。首次到达时播放器被用户要求保留为暂停，不能将其描述为“无人干预自动出声”。当前已恢复播放；后续新回报按偏好自动排队。用户本人听感仍未确认。

## 新增来源

| 来源 | 实现和本机证据 | 仍未验收 |
| --- | --- | --- |
| Antigravity CLI | 选择原生会话 `.db`；仅读取独立临时副本，结合 executor 终态、末步、无等待、summary fully-idle 与完整非截断最终答复；本机真实会话读到 1 条，并经原生接入窗口静默入箱 | 新轮次实时到达及自动播报、桌面版协议；只恢复最新可验证终态，不声称补齐全部历史 |
| Bot（Grok 客户端缓存） | 选择一个直接会话 `.blob`；同账号名册确认非群组 bot，按原生账号键哈希+bot ID 绑定；本机真实缓存读到 122 条，经窗口静默入箱；源文件内容前后相同 | 新消息实时到达与播报；不代表所有 Bot 平台；缓存可能仅含部分历史 |

Bot 的 `send-message` 是投递回报，状态始终显示“任务状态未知”。`message` 用户输入、thinking、事件和附件均不收。显式作者必须匹配；本机原生直接会话省略 author 时，只有名册确认的直接 bot、requestId、seq 和原生投递结构同时成立才允许按会话 ID 绑定。群组或身份不明不猜作者。首次保守解析无法收取该真实无 author 格式后，核对既有源适配器和真实字段结构，增加了这条明确规则及回归测试。

不读取 `sand-secrets.json`、钥匙串或登录凭据；绑定的是用户选定缓存的账号范围，不声称知道当前登录账号、不自动跟随账号切换。未修改 Bot 或 Antigravity 的配置、历史文件、hook、端口或进程。

## 恢复与验证

- 原生窗口接入后共有 130 条真实回报：Codex 7、Antigravity 1、Bot 122，新增历史均未播且待播 0。
- 来源指纹包括 Antigravity DB/WAL、summary DB/WAL 和全文日志，避免只看主 DB 修改时间漏报；源读取失败、版本/终态不明会显示诊断。
- 应用睡眠或轮询中断超过 15 秒后重新建立静默基线；Bot 超过 30 秒的延迟投递也静默。对尚无终态的 Antigravity 不伪造完成。
- `SourceConnection.source` 为可选字段，旧 v1 数据默认 Codex；已有收件箱不重置。
- [默认测试](logs/source-adapters-tests.txt)：43 项通过，4 项真实环境测试默认跳过。新增 native DB、未知终态/取消/忙碌、截断答复、源文件不变、Bot 作者/群组/账号隔离、旧连接迁移与睡眠恢复测试。
- [Antigravity 真实读取](logs/antigravity-real-source.txt)与 [Bot 真实读取](logs/bot-real-source.txt)：两项另行显式启用后通过；不使用 mock 代替真实数据。
- [最后的来源恢复测试](logs/source-resume-tests.txt)：最后仅调整提示文案后补验来源观察器。音频控制器本轮未修改；真实 Reed 播放是原生窗口操作。
- Debug/Release 构建及 ad-hoc 签名校验通过，安装更新到 `~/Applications/Sonori.app`；见 [构建日志](logs/source-adapters-build.txt)。

## 交付边界与下一步

构建、测试、真实数据入箱、系统语音播放、用户听音和发行分别记录。新来源的实时新事件仍未到达；没有向其他 agent 发送任务制造回报。SON-04 保持 in-progress，等待各来源实时事件及 Antigravity 桌面覆盖。SON-05 Yobiru 未开始；云端声音、摘要、完整无障碍和正式签名公证仍未完成。没有公开发布或推送，仓库暂无远端。

## 受验内容指纹

Package.swift、Sources 全部文件（含 CSQLite shim）、Tests Swift 文件及打包脚本按路径排序，路径 NUL 内容 NUL：`700f0a85fafb6e0321ac2bcebccc9f51a92d6a82614b72ae4155118c74fc8ed5`。安装版可执行文件 SHA-256：`8b613cf73aeb92875bfbed782c1e7d207a845b340cbebe26eb310a3c052b06c1`。

收尾时观察到并行新增的图标资源、原型、Edge TTS 调研及图标打包脚本改动，全部保留且不纳入本次提交。上述工作区指纹含当时打包脚本；本次提交的 Package/Sources/Tests 单独指纹为 `b51cbc14e117d93000981bb495e733555c21c623785ecfbbcb3c6bb372c7f0ea`。最终安装版重启显示 130 条回报、待播 0，当前会话实际音色 Reed 与未读状态保留。
