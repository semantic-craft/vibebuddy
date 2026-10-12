# 决策台账

项目方向由用户定，具体执行交给 Bot（2026-10-12，t389u：「开发项目这种事 委托给了你 定好方向 就不要问我 记台账」）。

规则：
- 每做一个影响方向、范围、流程或配置的决定，都在这里追加一条。最新的写在最上面，旧条目不改写。
- 「依据」写 PR、issue 或文档链接；如果依据是聊天里的用户原话，注明 Grok Bot「图灵」聊天的消息编号。

| 日期 | 决定 | 理由 | 依据链接 |
|---|---|---|---|
| 2026-10-12 | M5 [PR #17](https://github.com/semantic-craft/sonori/pull/17) 提交供审查；原生检查 42/42 与 fixture 测试通过，真实来源门槛仍保留，#6 不自动关闭 | 历史播放条移除后暴露 Emoji ⌘Space 对 ⇧⌘Space 的匹配冲突，采用 App 内精确修饰键路由，仍要求播放状态变化；搜索也走实际事件队列并验证焦点。XCTest 103 项（8 跳过）、Swift Testing 46 项，独立 PID 99623 通过，不将模拟数据当作真实来源验收 | [#6](https://github.com/semantic-craft/sonori/issues/6)、[本轮证据](qa/ui-v1-m5-smoke.json) |
| 2026-10-12 | M5 采用候选发现后显式确认；自动发现默认关闭，同稳定身份跟进文件轮换，新会话另行确认；Grok 首次确认固定 scope，多账号拒猜；Cursor 仅指定 transcript 路径且末条 assistant 静止 30 秒，完整无 LF 也接受 | 保留身份和账号边界，停止来源时取消扫描并拒收过期结果，首次/恢复静默。来源配置移入设置，历史仅列表与详情；旧摘要入口留通用页，不抢做 M6。所有代码与文档只经功能分支和 PR；真实四来源无本轮授权，保留待用户验收，审查和必要验收前不合并、不关闭 #6 | [#6](https://github.com/semantic-craft/sonori/issues/6)、[M5 验收](qa/ui-v1-m5.md)、2026-10-12 用户经入口协调的限定授权 |
| 2026-10-12 | 界面修整 PR #15 已 squash 合并为 `c0a086af1528f4d80de621d56ef07b2079d01390`，#13 已关闭；下一项 M5 #6，再按 M6 #7 → SON-09 #8 → SON-10 #9 推进 | 同值 @Published 通知是已复现的场景图重入原因：赋值前去重，开窗分轮并复用、reopen 延后；最终代码构建/全量测试/打包通过，PID 63139 的 34 项原生检查全 true。真机试听继续留 #9，不扩展本次交付 | [PR #15](https://github.com/semantic-craft/sonori/pull/15)、[验收清单](qa/ui-v1-polish.md)、[M5 #6](https://github.com/semantic-craft/sonori/issues/6) |
| 2026-10-12 | PR #15 已达到本次原生验收门槛，执行用户授权的 squash 合并；真实试听仍留 SON-10 #9 | 最终代码 `7858cb6` 标准 build/test/打包通过，独立 PID 63139 新生成 JSON 的 34 项 checks 全 true，包含窗口复用；早前失败不再代表最终版本 | [PR #15](https://github.com/semantic-craft/sonori/pull/15)、[最终证据](qa/ui-v1-polish-smoke.json) |
| 2026-10-12 | 同值判断移到 @Published 存储赋值之前；开窗按稳定 ID 复用，策略切换、创建与激活分主队列轮次执行，期间按 ID 防重入；reopen 延后且仅首次注册闭包 | 旧 didSet 虽阻止策略副作用，100 次同值回写仍触发 200 次通知并使场景图失效。只修发布边界后栈溢出消失；异步开窗作为额外保护。冒烟用稳定窗口 ID、有界等待和真实物理键码，保留状态断言 | [PR #15](https://github.com/semantic-craft/sonori/pull/15)、[验收](qa/ui-v1-polish.md) |
| 2026-10-12 | PR #15 保持开放，#13 不关闭；界面修整继续阻塞 M5 | 修复 `471a288` 已提交推送，正常宿主 build/test/打包均通过，但隔离进程 48366 打开阵容仍栈溢出、无 smoke JSON；遵循本次用户“失败写清原因，不合并”指令，不以单元测试代替原生验收 | [PR #15](https://github.com/semantic-craft/sonori/pull/15)、[本次验收](qa/ui-v1-polish.md) |
| 2026-10-12 | UI 修整采用 Settings 工具栏双面板；面板与菜单栏开关存 UI 偏好，隐藏菜单栏时保留 Dock；筛选用枚举，可用音色与锁定服务商分开展示，当前音色保留绑定语言；来源徽标只复用既有 readyPaths；补充：偏好同值回写和激活策略均须幂等，Esc 仅由侧栏处理，reopen 保存并直接调用 openWindow（含早到事件） | 优先保证可发现入口、键盘访问与可测展示逻辑，不变更 inbox 格式，不提前实施 M5/M6；修复 MenuBarExtra KVO 回写导致的栈溢出，并用副作用计数与同步回调覆盖回归；当前宿主验收和 Git 写入仍受限，未宣告交付 | [#13](https://github.com/semantic-craft/sonori/issues/13)、[PR #15](https://github.com/semantic-craft/sonori/pull/15)、[验收记录](qa/ui-v1-polish.md) |
| 2026-10-12 | 并行的 Codex 会话改用 `~/Projects/sonori/.worktrees/<名称>` 下的**独立 git clone**（`.git` 在工作目录里），不再用 `git worktree` | `git worktree` 的元数据放在主仓库 `.git/worktrees/` 下，超出 Codex workspace-write 沙箱的可写范围，导致文档和界面修整两个会话都无法 `git add`、开 PR。用独立 clone 后，Codex 能自己提交、推送、开 PR；`.worktrees/` 已写进主仓库的 `.git/info/exclude`，不会被提交 | 会话 01a12e11、01a12e1a 的最终回复；L-0003 补充建议 |
| 2026-10-12 | 用户把开发工作委托给 Bot：方向定下后不再逐项请用户确认，改为在本台账记录；每个 PR 都要同步更新 `docs/STATUS.md` 和本文件 | 减少打断用户；决定可追溯 | 图灵 t389u |
| 2026-10-12 | M4（PR #11）不等用户真机试听，直接合并；韩语和 Grok 的人耳试听标为「待真机」，放到 SON-10 发布验收时补 | 构建和测试已全部通过，改动可回退；用户明确表示不必等确认 | [PR #11](https://github.com/semantic-craft/sonori/pull/11)、[docs/qa/ui-v1-m4.md](qa/ui-v1-m4.md)、[#9](https://github.com/semantic-craft/sonori/issues/9)、图灵 t388u |
| 2026-10-12 | UI 审查结果分批处理：文档（AGENTS.md / README / STATUS）马上做；界面修整（P1-1、P1-3、P2-5、P2-6、P2-7）排在 M4 之后、M5 之前；P1-2、P1-4 并入 M5；P2-8、P2-9 并入 M6；P3（本地化、拆文件）放到 M6 之后 | 避免和正在做的里程碑改同一批文件；先补给 agent 看的说明，后续会话可以直接照着规范来 | UI 审查报告（Bot 工作区 `audit/ui-audit-20261012.md`）、图灵 t387s1613（11:03 回答「按推荐分批，文档现在做，界面 PR 排在 M4 后」） |
| 2026-10-12 | 实现类 Codex 会话统一用 gpt-6-astra、推理强度 medium | 用户指定 | 图灵 t383u |
| 2026-10-12 | 派活方式：Bot（图灵）先按 L-0003 在 Codex 桌面建一个空会话、命名、释放写锁，再通过 Yobiru 把提示词发给 Helios 的 Codex 入口会话，由入口转交并开跑；不再走预填链接、等用户手动发送 | 用户要求直接发，不用自己按发送 | 图灵 t378u（「走yobiru帮我直接发」）、t380u |
| 2026-10-12 | Codex 全局配置：`[sandbox_workspace_write] network_access = true`（10:47）；`approval_policy = "never"` 加 `sandbox_mode = "workspace-write"`（10:53）。属于全局设置，不只对本项目生效 | 让 Codex 能自己 fetch、push、开 PR，不必每次弹审批。用户级配置不支持按项目设置联网；放仓库内 `.codex/config.toml` 又会改动仓库 | 图灵 t381u（「放宽到可联网」）；`~/.codex/config.toml` 中的注释；备份文件 `~/.codex/config.toml.bak-20261012-sonori-net` |
| 2026-10-12 | Grok TTS 按 xAI 官方文档接入：`POST /v1/tts`，参数 `text`、`voice_id`、`language`；单次请求最多 6 万字符；音色列表用 `GET /v1/tts/voices` | 以官方文档为准，不凭印象实现 | [SPEC §3](planning/backlog/voice-app/SPEC-ui-v1.md)、docs.x.ai › Text to Speech（2026-10 查阅）、[PR #11](https://github.com/semantic-craft/sonori/pull/11) |
| 2026-10-12 | 分 6 期交付，每期一个 PR，只用 squash 合并，不 force push：M1 外壳 → M2 阵容 → M3 播放与服务商 → M4 Grok + 韩语 → M5 来源 → M6 两档提示与摘要；旧票 SON-01～10 改为对应到这些里程碑和 GitHub issue | 每期范围小、能单独验收，也方便回退 | [SPEC §8](planning/backlog/voice-app/SPEC-ui-v1.md)、[PR #10](https://github.com/semantic-craft/sonori/pull/10)、issue #5～#9 |
| 2026-10-12 | 规格里 5 个待定问题全部采用推荐答案：① 里程碑判断 = `★` / `[里程碑]` / `milestone` 关键词，或该 bot 开了「每次全文朗读」；② 只常驻菜单栏，没有 Dock 图标；③ Cursor 只读 agent-transcripts，不改 hooks；④ 摘要附上会话第一条用户消息，截断到 2000 字；⑤ 用私有仓库 semantic-craft/sonori，Edge TTS 改动并入 PR #1 | 用户全部采纳推荐 | [SPEC §9](planning/backlog/voice-app/SPEC-ui-v1.md)、[PR #1](https://github.com/semantic-craft/sonori/pull/1) |
| 2026-10-12 | 界面方向定为 A + B：A 菜单栏极简骨架，加上 B 的阵容卡片墙；C 浮动 HUD 暂缓 | A 打扰最少，B 管理多个 bot 最直观；C 的价值可以后面再验证 | [prototype/ui-directions/](../prototype/ui-directions/)、[SPEC §2](planning/backlog/voice-app/SPEC-ui-v1.md) |
