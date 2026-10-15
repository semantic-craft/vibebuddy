# Sonori 界面重做：审计与计划 v2（2026-10-12）

> 历史设计与审计记录，S1–S11 已合并。文中的“现状”、文件名和实施顺序属于制定时快照；当前进度与剩余验收以 [HANDOFF](HANDOFF.md) 为准，产品决定按 [DECISIONS](DECISIONS.md) 的后续条目更新。

> v1 已保存为 `ui-plan-v1.md`。v2 改为两层模型：先是**平台**，再是平台下的**说话者**（Bot、会话或 agent）。v1 的三个开放问题已拍板：只用列表，不保留卡片墙；「部门」改名为「分组」，并降级为可选项；历史做成弹出层。

审计对象：`codex/pearl-ui-20261012` @ `d37b02c`，与 main 上的 `4dff623`（PR #29）代码相同。截图在 `/workspace/sonori-audit/` 下：`lineup.png`、`settings-summary.png`、`settings-transition-glitch.png`、`capsule.png`。菜单栏弹窗没有截到，有关结论来自读代码，标记为〔代码〕。

---

## 零、现状：代码里来源和说话者是怎么建模的

- **身份**：`AgentIdentity(source, accountScope, stableAgentID)`（`SonoriCore/Models.swift`）。三元组就是主键，声音、规则和分组都挂在 `AgentProfile` 上。**没有独立于平台的说话者身份**，也没有别名或合并机制。代码注释还明确写了「显示名变化不能合并声音」（`YobiruSource.swift:51`）。
- **平台枚举**：`SourceKind`（`SourceDiscovery.swift`）只有 `codex`、`antigravity`、`grok-bot-cache`、`cursor` 四个。Yobiru 不在枚举里，作为 `"yobiru"` 字符串单独处理，界面上标为「Yobiru（可选）」。
- **现有的适配器（代码中实际存在，共 5 个）**：

| 平台 | 文件 | stableAgentID 是什么 | 生命周期 |
|---|---|---|---|
| Grok Bot | `BotCacheSource.swift` | bot id（固定名册） | **长期**，同一个 bot 一直在 |
| Codex | `CodexSource.swift` | 会话 id | **短期**，每个会话一个新身份 |
| Cursor | `CursorSource.swift` | agent-transcript id；scope 带 workspace | 短期 |
| Antigravity CLI | `AntigravitySource.swift`、`AntigravityNative.swift` | 会话 id | 短期 |
| Yobiru 回执 | `YobiruSource.swift` | 发送者 | 长期 |

- **接入方式**：先发现候选，再由用户逐个确认（`SourceConnection`，每个会话或文件一条）。「自动发现」**默认关闭**。同一身份文件轮换时会跟进，但**新会话必须另行确认**（DECISIONS M5）。
- **偏好**：`SourcePreferences` 只有 `disabledSources` 和 `grokScope`。**没有「平台默认声音」**：新说话者的音色在接入时按分组轮换分配（`AppModel.swift:221`）。**也没有清理**：结束的会话会一直留在阵容里。
- **结论**：两层模型的上层（平台）在数据中已经有了，就是 `source`，但界面上只是一行小字。短期会话会不断产生新的 `AgentProfile` 并永久堆积，这是阵容变乱的根本原因。

---

## 一、主要问题

1. **平台不可见，说话者混在一起**（lineup.png）。卡片上平台只是一行灰字「Codex · stub-account-0」，两个说话者都叫「同名 bot」，原始 ID 直接显示出来。Grok 的长期 bot 和 Codex 的一次性会话混在同一面墙上。HIG Writing：https://developer.apple.com/design/human-interface-guidelines/writing ；Layout：https://developer.apple.com/design/human-interface-guidelines/layout
2. **短期会话无限堆积**〔代码〕。每个 Codex、Cursor 或 Antigravity 会话都要手动确认，确认后又永不消失，导致阵容和菜单栏的头像条越来越长。HIG Managing notifications 的精神是让用户控制打扰：https://developer.apple.com/design/human-interface-guidelines/managing-notifications
3. **侧栏溢出窗口**（lineup.png，右侧被截断）。HIG Sidebars：https://developer.apple.com/design/human-interface-guidelines/sidebars
4. **设置要手动保存，说明文字太长**（settings-summary.png，三个保存按钮加两大段规则）。HIG Settings：https://developer.apple.com/design/human-interface-guidelines/settings
5. **「这个说话者怎么出声」被拆在四处**：阵容侧栏、卡片编辑窗、「摘要」页的朗读偏好、「声音服务商」页。HIG Settings
6. **切换设置页面时渲染错误**（settings-transition-glitch.png，文字镜像、内容空白）。HIG Accessibility：https://developer.apple.com/design/human-interface-guidelines/accessibility
7. **菜单栏弹窗像一个小窗口**〔代码〕。最近列表不显示来自哪个平台，快捷键是手写文本，「退出」藏在「…」菜单里。HIG The menu bar：https://developer.apple.com/design/human-interface-guidelines/the-menu-bar
8. **辅助功能**：卡片内嵌套按钮；连接状态只靠颜色点；拖拽没有键盘替代。HIG Accessibility；Drag and drop：https://developer.apple.com/design/human-interface-guidelines/drag-and-drop

---

## 二、两层模型

**平台**（`SourceKind` 加 Yobiru）在界面上对应一个注册表 `PlatformInfo`，**只在 App 层定义**，内容包括名称、SF Symbol 或单字徽标、颜色、说话者种类（「Bot」或「会话」）、是否短期。新平台只需要在注册表里加一行，界面自动出现。**今天只为已有的 5 个写注册项，不预先搭任何新适配器。**

**说话者** = 现有的 `AgentProfile`，身份保持三元组不变。显示规则：
- 名称：优先用来源给的显示名。没有显示名时，Grok 用 bot 名；Codex、Cursor、Antigravity 用「项目或工作区名 · 会话标题的前若干字」，最后才回退到「#短 id」。
- 平台徽标：名字前面加一个 14pt 的平台图标，既有颜色也有符号形状，不只靠颜色区分。原始三元组放在 tooltip 和检查器的「高级」里。
- 重名时：自动在名字后附上账号或工作区，比如「图灵 · 账号A」。

**声音继承**（新增一个可选字段，旧数据可以照常读）：
`说话者覆盖 → 平台默认 → 全局默认（系统声音）`
- `SourcePreferences` 增加 `defaults: [SourceKind: PlatformDefaults]`，包括音色、提示规则（只响提示音 / 里程碑朗读 / 全部朗读）、朗读方式。
- `AgentProfile` 的音色和规则在用户改过之后才算「覆盖」。检查器中显示「跟随 Codex 默认」，旁边有「改为单独设置」和「恢复跟随」。
- 原来的分组轮换分配**只在平台默认开启了「同平台自动错开音色」时使用**，这样多个 Grok bot 仍然能听出区别。Codex 会话默认共用一个音色，因为几十个会话没必要每个都配一个声音。

**短期说话者（Codex、Cursor、Antigravity 会话）**
- **自动出现**：每个平台增加「新会话自动接收」开关，默认开启（当前代码里自动发现默认关闭，需要改为这个新开关，并把决定记入 DECISIONS）。新会话直接用平台默认声音出现在阵容里，标记「新」，不再需要逐个确认。Grok 和 Yobiru 仍然保留首次确认账号范围的步骤（这是现有的安全约束，不改）。
- **合并**：不做身份合并（违反现有的身份边界）。改为**展示时折叠**：同一平台同一项目或工作区下的会话，在列表里折叠成一行「sonori · 3 个会话」，可以展开。声音一律跟随平台默认，除非用户单独覆盖了某个会话。
- **清理**：会话超过 7 天没有新回报，并且用户没有覆盖过它的设置，就自动归入「已结束」，隐藏起来，但历史保留。超过 30 天后从阵容中移除 profile（历史报告仍然保留名字和平台）。被用户覆盖过或钉住的会话永不自动清理。清理只改变显示和 profile，不碰任何来源文件。

---

## 三、界面重设计

### 1. 阵容窗口 = 平台侧栏 + 说话者列表 + 检查器（`NavigationSplitView` + `.inspector`）
- **侧栏，按平台分组**：「全部」，然后每个平台一行，显示图标、名称、说话者数量和状态（已连接 / 未连接 / 已停用 / 出错，用符号加文字表示）。点击右侧的 ⓘ 跳到「设置 › 来源」中对应平台。尚未接入的平台不在这里出现，只出现在设置里。
- 侧栏下方是可选的**「我的分组」**（原来的部门）。默认没有分组，用户手动创建后才显示。它只是跨平台的筛选标签，不再参与音色分配。这样保留了「把几个 bot 归一组」的能力，又不强迫所有人使用。
- **列表**（只用列表，不做卡片墙）：每行显示平台徽标、名称、音色或「跟随默认」、规则符号、最近一次回报的时间和 ▶ 试听。短期会话按项目折叠。底部筛选可以选「活跃 / 已结束」。
- **检查器**：顶部是平台徽标和名称（可以改名）。下面分四组：声音（跟随平台默认，或单独选择，带搜索和试听）；什么时候出声（三选一，加关键词）；朗读方式；高级（备用声音、原始身份、钉住）。
- 拖拽到「我的分组」的同时，也可以用右键「添加到分组 ▸」，键盘可用。

### 2. 菜单栏弹窗（宽 300）
- **正在播放**：平台徽标、说话者名和标题，右侧 ⏸ ⏭。不在播放时显示「安静」或「勿扰到 23:00」。
- **最近 6 条**：每条显示平台徽标、说话者、标题和相对时间。点击重播；右键可以「复制原文」「调整此说话者…」「调整 Codex 默认…」。待播多于 1 条时显示「还有 N 条 · 清空」。
- 底部用菜单项样式：勿扰（⌘⇧D）、历史…（打开**弹出层**，显示最近 50 条，可以按平台筛选）、阵容…、设置…、退出。
- 删掉头像条。
- 空状态：一句话加一个「连接平台…」按钮。

### 3. 设置：通用 / 来源 / 声音与摘要，全部改了就生效
- **来源**：用列表，每个平台一行，显示图标、名称、状态（「12 个会话 · 2 分钟前」「未找到 Codex 数据」「已停用」）和开关。点开一行后是平台详情：
  - 连接：Grok 和 Yobiru 显示「确认账号…」，会话类平台显示「新会话自动接收」开关，另外有「手动选择会话…」sheet；
  - **平台默认**：音色、提示规则、朗读方式、「同平台自动错开音色」；
  - 短期平台还有「自动隐藏已结束会话（7 天）」；
  - 高级：Grok 账号范围重置、Cursor 只读说明（一行）。
- **声音与摘要**：声音服务商和摘要服务各占一行，显示状态和「连接…」，点击后打开 sheet 填 Key，保存后自动测试。服务地址放进高级。去掉所有「保存」按钮，只在第一次发送正文前弹一次隐私确认。
- **通用**：播报部分（自动播报、勿扰时段、全局默认朗读方式和语言）、胶囊、登录启动；「隐藏菜单栏图标」放进高级。

### 4. 主要流程
- **首次使用**：引导中显示检测到的平台，以开关列表的形式出现；用户选择后，每个平台选一个默认声音并试听，完成。
- **日常**：听到声音时，能分辨是哪个平台、哪个说话者；打开菜单栏可以看最近列表、重播或暂停。
- **调整某个平台**：在最近列表右键选「调整 Codex 默认…」，进入设置的「来源 › Codex」。
- **调整单个说话者**：在最近列表右键，或在阵容里选中，在检查器中「改为单独设置」。
- **新会话**：自动出现并标「新」，用平台默认声音播报。不需要做任何操作。

### 范围（不做的事）
不写新适配器，不加平台无关的「人物」身份或跨平台合并，不改存储格式（只加可选字段），不改接收和播放管线，不做主题系统，不加 CI。

---

## 尺寸硬规则（2026-10-12 23:44 用户要求，所有切片必须遵守）

按钮和文字不得小于 Cursor 或 Grok Bot 的 macOS 应用：
- 正文至少 13pt（系统 `.body`）；次要文字至少 11pt（`.subheadline` 11pt / `.callout` 12pt），并且少用。任何地方都不得出现 9–10pt。macOS 上 `.footnote`、`.caption`、`.caption2` 都是 10pt，一律禁用。
- 控件使用常规尺寸，禁用 `.controlSize(.small)` 和 `.mini`。工具栏按钮和图标按钮的可点区域至少 28×28pt；菜单栏弹窗中的行高至少 28pt。
- 复核时，违反任意一条的 PR 一律拒绝。
- 间距、圆角、行高、卡片、动效等细则见 [DESIGN-SPEC](DESIGN-SPEC.md)（取代 DESIGN-TOKENS）。
- **S5.5**（在 S6 之前）：新增 `Design/Theme.swift`、`Design/AXID.swift`、共享组件，以及 `scripts/check-design.sh`；把 S1–S5 视图迁移到 token。S6–S8 都基于 token 构建。S8 负责清查已合并的 S1–S5（以及 S6–S7）。

## 四、实施切片（每片一个 PR）

| # | 内容 | 主要文件 | 估计 |
|---|---|---|---|
| S1 | 修复侧栏溢出（改用 `.inspector`）和设置切页时的渲染错误 | `LineupWall.swift`、`LineupVoiceDrawer.swift`、`PearlAppearance.swift`、`MenuBarShell.swift` | 小 |
| S2 | 平台注册表、徽标和显示名规则（只是展示，不改数据） | 新增 `SonoriApp/PlatformInfo.swift`；`LineupCatalog.swift`、`AppModel.swift`（`sourceLabel` 改为走注册表） | 小 |
| S3 | 菜单栏弹窗重写，加上平台显示和历史弹出层 | `MenuBarShell.swift`、`ShellShortcutRouter.swift`、`PlaybackController.swift`（只读暴露队列数量） | 中 |
| S4 | 声音继承：平台默认加说话者覆盖；在播放解析处按链条取值 | `SonoriCore/SourceDiscovery.swift`（`SourcePreferences.defaults`）、`Models.swift`（覆盖标记，可选字段）、`AppModel.swift`、`PlaybackController.swift`；加迁移测试和继承测试 | 中 |
| S5 | 设置重组：「来源」改为平台列表加详情，即改即生效 | `SourceSettingsView.swift`、`TextServiceEditor.swift`、`VoiceProviderSettingsView.swift`、`ShellPreferences.swift` | 中 |
| S6 | 阵容改为平台侧栏、列表和检查器；会话折叠；「我的分组」 | `LineupWall.swift`、`LineupVoiceDrawer.swift`、`SonoriCore/Lineup.swift` | 大 |
| S7 | 短期会话：自动接收、标「新」、7 天隐藏、30 天清理；更新 DECISIONS | `SonoriCore/SourceDiscovery.swift`、`AppModel.swift`、`InboxStore.swift`；`docs/DECISIONS.md` | 中 |
| S8 | 文案和辅助功能收尾，同步 `ShellSmokeAcceptance` | 全部视图、`ShellSmokeAcceptance.swift` | 小 |
| S9 | 阵容展示打磨：平台正文与长名称、中文相对时间、仅试听时的停止入口、历史工具栏、底部状态完整显示及 28pt 点击区；不改行为和数据 | `LineupWall.swift`、`MenuBarShell.swift`、`Design/` | 小 |
| S10 | 小修复：Codex 会话显示名跳过系统前导，优先来源标题或首条真实用户消息，缺失时回退「项目 · 会话」；未来时间及 5 秒以内显示「刚刚」，菜单栏、阵容、历史共用相对时间实现 | `CodexSource.swift`、`LineupCatalog.swift`、`AppModel.swift`、`RelativeTimeLabel.swift`、`SonoriApp.swift` | 小 |
| S11 | 会话标题清理通用化：共享 SessionTitle 清理用户包裹标签、系统前导和开头斜杠命令；覆盖 Codex、Cursor、Antigravity，空值回退「项目 · 会话」；只改显示名 | `SonoriCore/SessionTitle.swift`、`CodexSource.swift`、`LineupCatalog.swift` | 小 |

顺序：S1 → S2 → S3 → S4 → S5 → S6 → S7 → S8。S1 到 S3 只改展示，可以先给用户看效果。S4 和 S7 涉及数据和行为，需要测试并写入决定。

### 取舍
- **UX**：按平台分组后，几十个 Codex 会话不再淹没少数几个长期 Grok bot，平台默认也省掉了逐个配声音。代价是同一个平台的会话默认听起来一样，需要靠胶囊或弹窗上的名字区分；想区分的话可以打开「自动错开音色」。新会话自动接收会让「读哪些会话」不再由用户逐个确认。为此保留每个平台的总开关和停用功能，Grok 和 Yobiru 的账号确认也不变。
- **DX**：平台注册表让新平台只需要加一行界面配置。继承链在播放解析处集中处理一次，视图层不感知。新增字段都是可选的，旧的收件箱数据可以照常读。原生 SplitView、inspector 和 Form 可以替换大部分 Pearl 自定义样式。冒烟检查依赖窗口 id 和按钮标题，需要随各个切片一起更新。
- **AX**：平台徽标同时用形状和颜色加文字，不只靠颜色。列表和侧栏的选中状态、键盘导航都是原生行为。折叠组支持 VoiceOver 读出「3 个会话，已折叠」。拖拽有菜单替代。最终仍需要真机走一遍 VoiceOver。

## 五、已拍板（原 v1 的开放问题）
1. 只用列表，不保留卡片墙。
2. 「部门」改为可选的「我的分组」，只作为跨平台标签，不参与音色分配。
3. 历史做成菜单栏「历史…」打开的弹出层，可以按平台筛选。

## 六、S7 已确认
- 用户已批准会话类平台「新会话自动接收」默认开启，推翻 M5 中「自动发现默认关闭、新会话另行确认」的决定。保留每个平台的自动接收开关、平台停用，以及 Grok／Yobiru 首次确认；实施边界见 [DECISIONS](DECISIONS.md)。
