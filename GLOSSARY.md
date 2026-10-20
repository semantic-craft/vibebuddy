# Sonori

Sonori 收下各智能体的完成回报，按为它们配置的声音播报。本表只记领域用语，不记实现。

## 回报与收件

**平台（Platform）**：
产生回报的一种智能体工具，如 Claude Code、Codex、DeepSeek Harness、Antigravity。用户可逐个启用或停用。
_Avoid_：来源（指平台时）、provider

**会话（Session）**：
平台上一次连续的智能体对话，是回报的最小归属单位。
_Avoid_：agent（指会话时）、connection

**回报（Report）**：
智能体一轮工作结束时交回的一条消息，收下后进入历史，可被播报。
_Avoid_：消息、通知、completion

**回报收件（Report intake）**：
决定一条回报能否收下、归属哪个会话、是否自动播报的唯一入口；无论回报经文件读取还是 Hook 送达，规则相同。
_Avoid_：ingest、accept、导入

**历史回报（Historical report）**：
收下但不自动播报的回报，例如接入前已存在的、或到达时已过时的回报。
_Avoid_：旧回报、补收（指状态时）

**新会话（New session）**：
被自动收下、用户尚未看过的会话；用户手动确认接入的会话不是新会话。

## 说话者

**说话者（Speaker）**：
真正为回报发声的身份，持有声音与朗读设置。会话归并到说话者之下。
_Avoid_：角色、voice（指身份时）

**平台说话者（Platform speaker）**：
一个平台的默认说话者，平台的会话没有项目说话者时由它发声。

**项目说话者（Project speaker）**：
同一平台下按代码项目区分的说话者，该项目的会话由它发声。
