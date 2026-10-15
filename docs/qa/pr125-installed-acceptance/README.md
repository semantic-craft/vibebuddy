# PR #125 审阅与安装后验收

用户明确授权审阅、修复、通过后 squash 合并、更新本机安装，并补验真实收件与 Gemini 摘要；其他未提交改动不动。

## 合并前复核

固定差异 `9c2f367...a85b6fd`，规范与需求两轴独立复审均为 0 项发现。此次没有新的代码修复，不虚构新的红绿回归。重新执行时间、Grok Build、摘要保真和来源设置相关测试，26 项通过、0 失败；见 [日志](review-tests.txt)。原 378 项通过及 46 项隔离原生检查仍是前一轮绑定相同源码的证据，不计本轮重跑。

合并前记录在当时尚未安装；以下追加安装后的新证据。#9 的真人听感、完整辅助功能、断网恢复及独立安装等剩余范围不因本次授权自动完成。

## 安装与真实补验（2026-10-16，北京时间）

#125 于 2026-10-15 23:59:37 squash 合并为 `25e78d4362fc5e6d97ced298789ae633d4af69db`。从该主线提交构建普通包，再沿用原安装固定 Apple Development 身份签名；新旧 designated requirement 完全相同，无开发凭据加载配置。使用 `app-lifecycle.py install` 预览及 `--apply`，旧包保存为本机 `.Sonori-backups/5004e7a5bd544845a1108fe8c8aebf78.zip`。

实际安装为 `~/Applications/Sonori.app`，版本仍为 0.4.1 (5)，二进制 SHA-256 `d2a9e76ade73bf526d49a8d05c5c882d673f5634b9321e54c291bae9c04c08f5`，与本轮签名构建逐字一致，严格验签通过。版本号未提升，不是 GitHub 新版发布。[构建](build.txt)、[安装](install.txt)、[安装比较](installation.json)。

升级后正常扫描补收 46 条历史（Yobiru 34、Cursor 7、Grok Bot 5），队列保持 0；触发既有 2,000 条上限替换 46 条旧历史。因此不能声称升级前所有历史 ID 全保留，也不能将此前“清10待播时无历史缺失”冒充本次安装结果。整段 agents 数组还因新发现 1 个身份、35 个 sessionEnded 状态改变而不同；逐项核对既有说话者配置、平台默认、摘要、来源、暂停及安静时段均保持原值。原始整体比较的 false 保留，不篡改成 true。

### 新回报链路

[脱敏实际回报](receipts.json)保存受控正文、摘要、模型、声音及状态；不保存凭据或其他真实正文。下表成功项均为本轮安装后真实 CLI 产生、live receipt、milestone、Grok 正文 `played`，无 fallback。

| 来源／样本 | 实际结果 |
| --- | --- |
| OpenCode `SONORI-PR125-OPENCODE` | V2 插件仍可接收，Leo 中文完整播放 |
| Grok Build `SONORI-PR125-GROK-V4` | 复用此前失败的 UUIDv4 会话；sourceTimeUnknown=true、零来源时间仍保留，Rex 中文完整播放 |
| Cursor `SONORI-PR125-CURSOR-LIVE` | sourceTimeUnknown=true、独立 receivedAt；新回报实时入箱，Atlas 中文完整播放 |
| Codex `SONORI-PR125-GEMINI` | Gemini 3.8 Flash 摘要后 Eve 中文完整播放 |
| Codex 原反例 `SONORI-GROK-E2E-CODEX-PLAY` | 原文完全相同的新一轮回报，Gemini 3.8 Flash 新生成摘要后 Eve 中文完整播放 |

Cursor CLI 首次因临时目录未 trust 而退出，未算成功；对本轮自有临时目录使用 `--trust` 后执行。第一条 Cursor 回复被重新接入流程静默补收（unplayed），另发第二条独有标记取得 live/played，不把历史补收计作实时成功。Grok Build 仅临时启用，验后恢复停用。

### Gemini 同反例质量

原文：“[里程碑] SONORI-GROK-E2E-CODEX-PLAY：这是一条真实音色测试回报，验证接收和播放，不代表人工听感已经通过。”

旧输出无依据地写“已完成……成功验证……”。新版实际摘要：

> 本次发出了一条真实音色测试回报，用于验证接收和播放功能。该记录仅说明测试用途，明确指出不代表人工听感已经通过，目前尚未出具具体测试结果。

另一新标记样本实际摘要：

> 发送了 SONORI-PR125-GEMINI 真实音色测试回报，用于验证接收和播放。目前并未提供接收与播放的实际结果，且明确说明这不代表人工听感已经通过。

两个样本均保留用途与未验范围，没有新增接收／播放成功断言；实际历史界面显示“Grok · Eve · 中文”“gemini-3.8-flash”和同一摘要，正文已播。这里只证明这两个中文样本通过，不保证所有模型输出或日语摘要已全面验证。

### 重启与收尾

真实安装正常退出重开后，6 条受控记录逐字段相同且 ID 唯一，其中 5 条 played、1 条历史 unplayed；未知时间没有折叠或重新排队，队列 0，来源与声音等设置不变。仅一个日常 Sonori 进程运行，Grok Build 已停用。见[重启核对](restart.json)。

注册收尾对生成包注销返回 -10814，保留[原始警告](registration.txt)；随后查询注册表确认生成路径未注册、安装路径已注册。没有删除其他副本或改动其他工作区。

未跑：日语新提示线上质量、全面模型质量、真人听感、真正断网恢复、完整辅助功能、注销登录项、陌生用户安装及旧版降级。启动时短暂出现 Antigravity unreadable 状态，本轮未触及该来源代码或重跑其链路，不计为全部来源本版重新通过。#9 保持开放。
