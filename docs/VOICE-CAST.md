# 日语声音分配（2026-10-13，部分完成）

通过 Codex computer use 操作 `~/Applications/Sonori.app`，以下两项已在阵容声音抽屉读回确认。此表不是全部说话者的完成清单；平台默认和其余活跃说话者仍未完成，原因见备注。Refs #9。

| 说话者 | 平台 | 服务商 | 声音 | 性别 |
|---|---|---|---|---|
| 亚里士多德 | Grok Bot | Grok | Ara（日语筛选下选择） | 女声候选，待听辨核实 |
| grok @ grok-bot-box.tail.xwzhang.com | Yobiru | Apple 系统声音 | Kyoko（ja-JP） | 女（用户提供的已安装清单） |

## 备注

- **Grok 密钥来源：** 设置 › 声音与摘要 › Grok 连接面板显示「由 1Password 提供密钥，更新后请重新启动。」；最初为「已保存 · 待测试」，Ara 试听后服务商列表显示「Grok 已连接」。本轮未显示、复制或读取密钥内容。
- **试听证据：** 在日语音色目录内逐一试选 Ara、Kyoko、Flo、Sandy、Shelley、Grandma，并点击「试听当前声音」，观察到「停止声音试听」控件。系统女声候选借用 Yobiru 抽屉试听，最后恢复并读回 Kyoko；亚里士多德最后读回 Ara。界面只有选择后试听入口，因此采用“试选 → 试听 → 保留/恢复”的顺序。computer use 不返回系统音频，尚不能确认实际发声内容、音质或性别听感；不能将播放状态当作人耳确认日语。当前源码的 `PlaybackController.preview` 对 `ja` 语言绑定使用日语示例，只是补充静态证据，不代替实际听辨。
- **可用范围：** Grok 已通过本次 GUI 试听进入「已连接」；Apple 五个已安装日语女声已触发试听。Edge 显示「待连接」，本轮未走到首次发送同意框，Nanami、Keita 尚未试听或分配。Qwen（千问）、OpenAI、Doubao（豆包）、MiniMax、Gemini 均显示「未连接」，未使用。摘要服务也显示「未连接」，本轮未改朗读方式或翻译设置。
- **容量不足：** 按当前目录及已安装清单，Grok 28 个多语种声音、Edge 2 个日语声音、Apple 9 个日语声音最多提供 39 个“服务商 + 声音名”组合，尚未全部验证可用，不能覆盖数百位说话者且全部不重复。[xAI 官方音色目录](https://docs.x.ai/developers/model-capabilities/audio/text-to-speech)列出 Grok 候选。已完成两项互不重复；其余活跃和已结束说话者均未纳入本轮完成范围，也未验证与既有配置全局去重。后续应继续优先活跃说话者，不得因声音不足复用后宣称唯一。
- **平台默认未完成：** 计划分别为 Grok Bot / Codex / Cursor / Antigravity CLI / Yobiru 设置 Kyoko / Flo / Sandy / Shelley / Grandma（日语女声），这五个候选已逐一触发试听，但默认设置未成功读回，不能视为已应用。平台默认菜单的 Grok 候选显示 `zh-CN`，故未把它们当作日语默认。默认模板不计作独立说话者。
- **GUI 阻塞：** 从 Ara 试切 Kyoko 时，亚里士多德一度显示「系统声音（暂不可用）」，已恢复 Ara；Yobiru 上 Kyoko 正常显示。随后在平台默认设置阶段，computer use 出现 `noWindowsAvailable`，并反复报 `-10005 timeoutReached`；按指定路径、bundle ID 重连及重置工具会话后仍失败。尚无法区分应用无响应与控制工具故障。没有重启或终止应用，没有操作其他 App、打开其他副本、下载声音或修改代码。

本次按用户要求只新增此文件，不更新 HANDOFF/DECISIONS；文档以草稿 PR 留存，#9 保持开放，整项配置任务尚未完成。
