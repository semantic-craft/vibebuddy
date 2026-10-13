# 日语声音分配（2026-10-13）

Refs #9。长期说话者与会话平台默认各用一个互不重复的日语女声。

## 长期说话者

| 说话者 | 平台 | 服务商 | 声音 | 语言 | 确认方式 |
|---|---|---|---|---|---|
| 亚里士多德 | Grok Bot | Grok | Ara | ja-JP | 阵容抽屉读回（Codex computer use）+ 数据文件读回 |
| grok @ grok-bot-box.tail.xwzhang.com | Yobiru | Apple 系统声音 | Kyoko | ja-JP | 阵容抽屉读回 + 数据文件读回 |

## 会话平台默认

| 平台 | 服务商 | 声音 | 语言 | 写入方式 |
|---|---|---|---|---|
| Codex | Grok | Eve | ja-JP | 数据文件（GUI 菜单只提供 zh-CN 的 Grok 绑定） |
| Cursor | Apple 系统声音 | Flo | ja-JP | GUI 设置后超时；数据文件读回确认已保存 |
| Antigravity CLI | Apple 系统声音 | Sandy | ja-JP | 数据文件 |

Grok Bot 平台默认（Kyoko）保留原值；默认模板不计作独立说话者。

## 过程与限制

- #56 合并后重装，阵容只显示活跃会话。Codex computer use 读回两位长期说话者无误，但设置 Cursor 默认后再次出现 `-10005 noWindowsAvailable`，按约定停止 GUI。
- 回退：正常退出 Sonori → 备份 `inbox-v1.json`（`.git/data-backup-20261013-pre-cast/`）→ 按 `PlatformDefaults.voice`（`sourcePreferences.defaults[平台].voice`，与 GUI 写入格式相同）写入 Codex、Antigravity → 重新启动。应用运行后数据文件保留这些值。
- 性别依据：Apple 声音清单（Kyoko、Flo、Sandy、Shelley 为女声）；Grok Ara、Eve 按 xAI 音色目录为女声，尚未人耳听辨。
- Edge（Nanami）仍为「待连接」，未使用；其他服务商未连接。
- 未读取或打印密钥，未下载系统声音，未改代码。
- 试听：Ara、Kyoko、Flo、Sandy 曾在上一轮 GUI 中触发试听；Eve 的平台默认尚未在界面试听。
