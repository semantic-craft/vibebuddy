# Sonori：Cindy 本机任务完成播报

- 作者：semantic-craft
- 状态：设计已批准（2026-11-04）；尚未实现、安装或验收
- 日期：2026-11-04
- 输入：用户要求先看 Cindy 源码，为本机 Cindy 的任务完成回报设计播报支持，尽量复用 Sonori 现有链路，以简单、稳定、可维护为准。
- 范围：本机 Cindy 最终回复播报；本文批准的是设计，产品实现另行开展。
- Cindy 源码基线：`makecindy/cindy@592b6f8565e2e7a23356bf770d9899010ee18cf0`。这是本次查询到的 main 提交，不代表本机安装版本。

## Overview（概述）

用户在本机 Cindy 中完成一轮任务后，由 Sonori 接收该轮最终回报，沿现有收件箱、摘要、说话者配置和播放队列播报。用户不必复制回复，也不必为 Cindy 再配置一套语音服务。

设计先解决 Cindy 到 Sonori 的事件与内容交接。现有播报链路是否需要调整，应由具体缺口决定；不先建通用插件框架，不因新增来源重写摘要或音频模块。采用出口 hook、随包 Node worker 和 Sonori 现有 HTTP 接收器。

## The Problem（问题）

Sonori 当前的平台注册表没有 Cindy。Cindy 内部的引擎事件不能直接视作外部可订阅接口；其插件接口也明确区分不含正文的完成通知与可读取正文的出口 hook。因此，“已经支持 Claude Code / Codex”不足以证明已经支持 Cindy。

播报需要同时确定三件事：哪一个会话的哪一轮确实结束、这一轮可播的最终文本是什么、这份回报是否已经收过。只有会话状态变化会误播中断或历史回复；只有文本变化会把流式片段当成完成，也无法可靠区分内容相同的不同回合。

## Goals（目标）

1. 用户启用 Cindy 来源后，新完成且有可读正文的目标回合进入 Sonori，使用既有摘要、语言、音色和播放设置。
2. 保留 Cindy 来源及稳定会话身份；明确每轮的去重依据。并发会话互不串稿，同一事件重复送达不重复播报，不以正文哈希代替回合身份。
3. 区分最终回复、流式文本、思考、工具结果、停止及错误。没有可靠完成证据时不宣布成功；明确结束也不等于任务目标已经实现。
4. 首次启用和重新启动不批量朗读旧记录。连接中断后的漏报边界必须明确，不能把“尽力接收”写成保证不丢。
5. 复用 Sonori 的平台开关、收件入口、摘要和音频链路；只为 Cindy 独有的数据格式与生命周期增加必要适配。
6. 关闭来源后停止接收；Cindy 或 Sonori 不在运行时，不影响 Cindy 正常对话。错误状态须可辨认。
7. 设计与离线验证使用公开源码及 fixture，不读取真实凭据或真实 Claude/Codex 配置，不安装插件或 App。

## Non-Goals（不做的事）

- 本文仅交付设计，不代表产品代码已实现、安装或发布。
- 首版范围不包含跨设备同步、远程主机接入、历史会话补播和全量会话导入。
- 不增加任务开始、思考过程、工具调用或审批请求的播报。
- 不为 Cindy 单独开发摘要引擎、语音供应商或播放队列。
- 不承诺覆盖自动化、后台 worker、所有伙伴会话；这些来源是否可用需要逐项证据，不能由“任务完成”一词默认扩大。

## 源码依据与当前判断

以下是已选设计的源码依据，不代表真实运行验收。

| 核对项 | 已观察到的事实 | 对设计的影响 |
| --- | --- | --- |
| Cindy 引擎事件 | `AgentEventType` 区分 `text`、`thinking`、`done` 和 `error`；错误是否终止回合还有独立语义。[源码](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/packages/maker-core/src/types/events.ts#L27-L88) | 存在内部完成事件，但不据此假定 Sonori 可以从外部订阅。 |
| Cindy 插件旁听 | 官方参考说明 `did-turn-end` 带 `sessionId`、`endReason` 等元数据，不带正文；事件缓冲可丢失，且排除部分后台及自动续跑回合。[接口说明](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/resources/system-skills/cindy-plugin-creator/references/plugin-event-subscriptions.md#L26-L46) | 单独订阅完成通知不足以完成朗读；覆盖范围与漏报处理必须写清。 |
| Cindy 出口 hook | 官方参考说明 `will-assistant-message` 提供 `sessionId`、全文及可选模型信息；后台处理不阻塞下一轮，超时为五分钟，允许 `allow`。它申请的是“可读取并重写 AI 的回复”，多个插件按序处理。[接口说明](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/resources/system-skills/cindy-plugin-creator/references/plugin-message-hooks.md#L1-L44) | 有正文接入候选，但权限比单纯旁听大。不能套用入口 hook 的三秒超时；也不能先认定拿到的文本必定等于所有插件处理后的最终显示文本。调用点核对见技术方案。 |
| Cindy 数据库结束标记 | `last_turn_ended_at` 包括正常完成、终止错误、关闭、停止、协调收尾，以及用户确认旧中断；起止写入是异步的。[源码](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/src/main/localDb/sessionActiveTurn.ts#L1-L49) | 只读数据库仍是待研究的候选；不能仅靠这个时间戳判定成功或选取上一条 assistant 正文。 |
| Sonori 统一接收 | `HookCompletion` 已携带来源、会话、回报原生编号、文本、时间、工作目录和传输类型；`HookIngest.receive` 负责平台开关、身份匹配与入箱。[源码](../../Sources/SonoriCore/HookIngest.swift) | Cindy 适配可以以该模型为交接边界。当前 `HookPayload.decode` 只接受列出的来源，不能未经改动直接投一个 Cindy JSON。 |
| Sonori 文件接入 | DSH 监听已有独立生命周期控制，并把解析结果交给统一接收入口；其启动器依赖 DSH App 的运行时路径。[源码](../../Sources/SonoriApp/DSHFileReception.swift) | 可参考启停及入箱方式，不能直接照搬 Cindy 不具备的运行时布局，也不应默认新增 Node 进程。 |

## Technical Plan（技术方案）

用户已选择路线 A：Cindy 出口 hook → 随包 Node worker → Sonori 现有 HTTP 接口。用户补充的验收原则是“简单、可靠、易自我验证”。路线 B 的材料保留为比较依据，不进入实现范围。

### 1. 接口实现核对

**出口 hook 的真实触发点。** `sessionEventTerminal.ts:586–609` 只在 `done`、非自动续跑边界、非配对失败结束、有 assistant 持久编号且 `data.result` 是非空字符串等条件下调用出口 hook。`assistantReplyHook.ts:18–26` 过滤 `is_error` 以及 `failed/cancelled/interrupted` 状态；`index.ts:3336–3383` 继续检查会话资格与账号代次。因此插件路线可以利用 Cindy 的完成筛选，无需自行拼流式文本。但这里依赖上游事件的具体字段，不能由这些守卫推定所有引擎、所有错误形状都已覆盖，必须用相应事件 fixture 验证。[触发实现](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/src/main/maker-ipc/sessionEventTerminal.ts#L586-L609)、[完成筛选](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/src/main/cindy-brain/assistantReplyHook.ts#L18-L26)。

**持久消息 ID 没有传给插件。** 宿主内部拿到了 `clientId`，但调用 `screenAssistantMessage` 时只传 `sessionId` 和 `text`；插件最终收到 `sessionId/text/model?`、时间及新生成的 `hookId`。`hookId` 来自 `randomUUID()`，只标识一次插件询问。插件自身重试可以原样保留它，但宿主重新发起 hook 后不能据此辨认是不是同一轮。不能在文档中把它改称稳定的 Cindy turn ID。[宿主装配](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/src/main/cindy-brain/index.ts#L3336-L3383)、[网关载荷与 ID](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/src/main/cindy-brain/subscriptionGateway.ts#L684-L750)。

**普通插件不能直接 fetch 本机 HTTP，但可声明 Node worker。** `networkSlot.parseTargetUrl` 强制 HTTPS 与默认 443 端口，故直接 `cindy.fetch(http://127.0.0.1:9876/...)` 不成立。Cindy 的 Node worker 是另一种明确声明的能力：随插件运行独立进程，通过 JSON-RPC 调用；宿主使用自带的运行时加载插件入口，无需用户另外安装 Node。该能力权限更广，不能把它描述成普通沙箱网络权限。Node broker 将请求参数限制为 256 KiB，并有空闲退出和停止机制。[网络校验](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/src/main/cindy-brain/networkSlot.ts#L730-L742)、[Node 能力说明](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/resources/system-skills/cindy-plugin-creator/references/plugin-node-worker.md#L1-L63)、[worker 启动实现](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/src/main/cindy-brain/nodeRuntimeBroker.ts#L1870-L1895)。本次未实际安装运行 worker，HTTP 可达性仍需隔离验收。

**SQLite 中有比会话时间戳更好的候选信号。** `markAssistantTurnBoundary` 在 assistant 消息的 `agent_meta` 上写 `turnCompleted: true/false`，且消息具有 `(session_id, client_id)` 唯一约束。失败配对事件不会简单覆盖已有 false 标记。但这里标记的是 SDK 回合边界；源码明确说明其粒度比用户消息更细，不能等同于一次用户任务的最终结束。标记也是对既有行的更新，按 `created_at` 或新增 rowid 追尾会漏掉它；rowid 还可能在 VACUUM 后改变。[标记实现](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/src/main/messagePersistBroadcaster.ts#L609-L660)、[终态调用点](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/src/main/maker-ipc/sessionEventTerminal.ts#L229-L249)、[消息表](https://github.com/makecindy/cindy/blob/592b6f8565e2e7a23356bf770d9899010ee18cf0/apps/desktop/src/main/localDb/schema.ts#L895-L978)。

### 2. 两条路线共用的 Sonori 边界

```mermaid
flowchart LR
  A[Cindy 来源适配] --> B[HookCompletion]
  B --> C[HookIngest.receive]
  C --> D[InboxStore.admit]
  D --> E[现有摘要与语言检查]
  E --> F[现有音色与播放队列]
```

- 来源固定为 `cindy`，在 `Platform` 登记为默认关闭；不能伪装成 `codex` 或 `claude-code`，否则平台开关、说话者和去重范围都会混淆。
- 适配器只交付事实：会话键、事件或消息编号、可播文本、事件时间，以及确实可取得的工作目录。上下文缺失则留空，不再读其他来源补正文。
- `HookIngest.receive` 与 `InboxStore.admit` 继续拥有身份、去重和入队。不得另建 Cindy 收件箱、摘要服务或播放器。
- `HookPayload.decode` 当前不接受 Cindy，HTTP 路线须显式加入 Cindy 解码分支。文件路线可以直接生成 `HookCompletion`，无需绕本机 HTTP。
- 既有 `SourceRoots` 身份作用域也要核对；若有多个 Cindy 账号或数据根，会话键需要明确隔离，不能仅凭昵称区分。
- 遵守 `docs/DECISIONS.md` 的“正文只在内存”：不增加桥接正文文件、持久重试队列或正文日志。关闭与重启后，旧回报不补播。

可复用的真实入口：[HookIngest.swift](../../Sources/SonoriCore/HookIngest.swift)、[HookReception.swift](../../Sources/SonoriApp/HookReception.swift)、[Platform.swift](../../Sources/SonoriCore/Platform.swift)。Sonori 本次代码基线为 `4a6a7b0e66f3211d5365d6494b1de989e6cd31c4`。

### 3. 路线 A：Cindy 出口 hook + 随包 Node worker + 现有 HTTP

```text
Cindy 成功回复出口 hook
  → 小型 Sonori 插件 main.js
  → Cindy 管理的 Node worker（一次本机 POST）
  → Sonori /hook?agent=cindy
  → Cindy 解码 → HookCompletion → 现有链路
```

**接入机制。** 插件只订阅 `will-assistant-message`，不订阅思考、工具或用户输入。收到事件后校验正文与 ID，交给 Node worker；worker 用 Node 内置 HTTP 模块发送到 Sonori 的本机监听器。插件始终以 `allow` 收尾，不改写或渲染 Cindy 回复，不等待摘要或语音播放。

**复用范围。** 使用现有 `/hook`、Bearer 鉴权、请求长度校验、HTTP 结果及统一入箱。worker 不额外监听端口，不运行 shell，不下载依赖；启动与退出交给 Cindy。新代码主要是插件薄桥、Cindy 载荷解析、平台注册和配置入口。

**交付与鉴权。** 最终使用 Cindy 受支持的插件导入/安装入口，不能直接修改它的安装库。worker 使用 Sonori 自己的 hook 接入凭据，不借用 Cindy 的模型凭据；令牌只留 worker 内存，不回传到插件 UI、RPC 响应或日志。配置与安全传递方式按详细实施计划的 worker 只读规则执行，不要求用户在聊天里粘贴令牌。设计核对未读取任何真实令牌。

**消息约定。** Cindy 专用载荷显式带协议版本、`session_id`、`delivery_id`、`text` 与事件时间；`delivery_id` 使用当前 hook 的 ID，名称明确承认它是投递身份。不要沿用 `turn_id` 的命名暗示宿主保证了跨重启稳定性。Sonori 内部 `nativeID` 可由此构造。参数与 JSON 转义后的总字节都必须满足 Cindy 的 256 KiB RPC 限制，超过时明确拒收，不能截断出一份看似完整的结论。

**失效处理。** 默认只做一次短时、有上限的 POST，不构建后台重试服务；无论发送成功与否都回 `allow`。现有 HTTP 的 201 表示接收，200 表示重复，403 表示来源关闭，均不代表语音已播完。Cindy/插件/Sonori 重启或 Sonori 暂不可达时允许漏报；不保存正文补送。若以后增加重试，须同时解决 Sonori 重启清空去重状态后的重复播报，不能只加重试循环。

**成立条件与弱点。** 用户接受安装插件以及 Node 能力授权；目标回合确实触发当前版本出口 hook。该路线复用 HTTP 接收路径最多，也避免追随 SQLite 结构。但宿主再次发出同轮 hook 时没有持久消息 ID可供合并，不能承诺严格每轮一次；多个出口插件的后续 rewrite 还可能使最终显示正文不同于已播文本。若用户要求“所有后处理完成后的文字”和“跨宿主重发仍严格去重”，当前公开载荷不够，需要上游补出稳定消息 ID 与最终通知接口，不能靠 Sonori 猜测。

### 4. 验证安排与当前证据边界

实现时，先用公开事件 fixture 验证：普通完成、失败、取消、自动续跑、多会话、相同正文不同回合、重复投递、关闭来源、重启基线、超长载荷与异常格式。再做 Cindy 到隔离 Sonori 的实际传输验收，最后独立确认摘要和声音；入箱成功不能冒充播报成功。

目前仅完成公开源码静态阅读与 Sonori 调用链核对，未运行 Cindy、安装插件、访问真实数据库、构建 App 或执行行为测试。XERJ 对 `sonoriref-ccusage` 的检索因本机节点不可达而失败，已回到源码阅读；未启动或安装节点。

## Open Questions（后续待解决）

- 路线 A 已选择。严格跨宿主重新生成事件的去重仍不在当前接口能保证的范围；不得把投递 ID 写成持久回合 ID。
- A 的插件分发、Node 能力授权、Sonori hook 配置传递及已安装 Cindy 版本兼容，尚待核实；不因源码支持就推定安装版支持。
- A 要验证与现有 Claude Code / Codex 来源是否重叠。不能用文本相同做跨来源去重，也不能擅自关闭用户的全局来源；若有重叠，必须取得可靠的宿主身份映射后明确唯一归属。
- 首版统一使用 Cindy 平台说话者。出口 hook 不带工作目录，不另读数据库补充项目归属。

## Alternatives Considered（替代方案）

### 只读 Cindy 数据库

作者选择 A 后，本版不采用此路线。它省去 Cindy 插件安装，并提供持久消息 ID；代价是 Sonori 必须解释 Cindy 内部的完成标记、异步行更新与 SDK 回合语义，维护面超出一个传输适配。已发现的 `turnCompleted` 只证明有候选信号，不证明已经能可靠识别用户所需终态。

### 普通插件直接调用 cindy.fetch

不采用，原因是已核实的接口限制，而非偏好：它要求 HTTPS 默认端口，不能直接访问现有 Sonori 本机 HTTP 接口。不为这项功能新增公网中转、TLS 代理或改变 Cindy 的网络限制。

### 插件先把正文写入文件，Sonori 再监听

不采用。它增加文件协议、保留及清理责任，也违背 Sonori 现行“正文只在内存”的约定。现有 HTTP 已有接收结果，无需再建正文落盘通道。

### 请求上游新增最终回复通知

不作为本版交付依赖。如果以后需要持久消息 ID、全部插件改写后的最终正文，以及更强的投递保证，可单独提出上游接口需求。本版不修改或分叉 Cindy，不把未来上游能力写成已存在。

## 验证约束：由产品行为证明接入有效

以下是已选路线的验证设计，不是已执行的测试记录。

### 让失败可见、检查可重复

- 一个检查入口：将新增离线行为检查接入现有 `scripts/check`。不另造一套长期运行的测试服务，不要求真实凭据或真实用户会话。当前入口已经运行 Node 的 DSH 检查，桥接测试可使用同一现成 Node 工具链和内置测试能力，不新增测试依赖。
- 同一份合成事件贯穿插件回调、Node 请求、HTTP 载荷及 Swift 解码；每层验证它实际收到和交出的内容，避免各层各自编一份“刚好通过”的数据。
- Node 的 HTTP 结果与插件返回的 `allow` 分开断言。接收端拒绝、离线或超时，不能影响 Cindy 回复原样完成；成功也只说明 Sonori 接收，不能显示成已朗读。
- 诊断只记录阶段和原因代码，不记录正文、令牌或原始会话 ID。HTTP 沿用已有 201/200/403 等语义，不增加一套平行状态协议。
- 任何未覆盖的真实宿主行为都标为未验证；模拟 hook 不能证明当前安装版 Cindy 一定触发该 hook。

### 有收益的行为检查

| 行为 | 必须证明的结果 |
| --- | --- |
| 合法出口事件 | 从插件交到真实本机测试 HTTP 服务的正文、来源及投递 ID 保持一致；进入隔离 Inbox 后只产生一条目标回报 |
| 重复投递 | 同一会话、同一投递 ID 重复送达不重复入队；同正文但不同 ID 仍分别接收 |
| 失败放行 | 拒连、超时、401、403、413、服务端错误时仍返回 `allow`，不改正文、不重试循环、不遗留连接 |
| 明确边界 | 非目标事件、空正文、缺 ID、未知协议版本或超限载荷被明确忽略或拒收；JSON 转义后的 RPC 总量也校验 |
| 鉴权与隔离 | 只向指定回环端点发送，携带测试令牌；不跟随重定向、不从环境变量取得业务凭据、不访问真实 home |
| 来源开关 | Cindy 默认关闭；开启后正常入箱，关闭后不入队；不改变其他平台设置 |
| 生命周期 | 回调及请求有有限截止时间；停止和退出后没有活跃句柄；不写正文文件，不建立重启补送队列 |

这些测试应直接覆盖新增行为，在产品尚不支持 Cindy 时失败。已有 HTTP 鉴权测试无需复制一遍；复用现有覆盖，新增 Cindy 载荷与桥接自身特有的检查即可。

### 分开报告三层证据

1. **离线自动验证**：合成事件、临时令牌与测试 HTTP 服务、Swift 收件行为；由 `scripts/check` 统一运行。
2. **隔离 Sonori 验证**：使用 `app-lifecycle.py` 管理的 QA 实例，沿既有 `--hook-port`、`--hook-token-file` 和隔离数据机制发送合成回报，核对接收与实际播放阶段。不得绕过统一实例管理从 agent shell 启动日常 App。具体入口参数在实现计划中核实。
3. **真实 Cindy 宿主验证**：在允许的隔离宿主条件下验证插件加载、出口事件覆盖、失败放行与并发；当前规则不允许代理安装插件或 App，因此不能悄悄在日常 Cindy 安装来补这层证据。若没有现成的隔离装载方式，真实宿主验收如实保留，离线通过不等于该项通过。

人耳听感不混入自动检查通过率。若后续实现沿用未改变的摘要与音频路径，不扩大成人工复验所有供应商；只保留本次 Cindy 接入实际引入且自动检查覆盖不到的风险。

## Detailed Implementation（详细实施计划）

本节于 2026-11-04 批准。以下文件和命令是实施计划，不代表已经创建或执行。实现基线以实施时的工作树为准，保留并复核其他任务改动。

### 版本与安装边界

只读检查 `/Applications/Cindy.app/Contents/Info.plist` 得到版本 `0.1.124`、bundle ID `com.xd.cindy`。官方 `v0.1.124` 对应提交 `a5bd13c69b9f984ebee5fe32c737e489b6ab47dc`。已比对该版本与前述 main：出口 hook 的筛选与终态调用文件、Node broker 相同；订阅网关的差异涉及旁听发现等逻辑，出口 hook 载荷仍无持久消息 ID。清单所需的订阅和 Node 能力没有在这次比较中改变。

**打包安装以发布版为准。** 该发布版的 Forge 新装默认个人 root（namespace 为 null），不同于前面 main 文档的 local namespace；不得把 main 的安装参数直接照搬。此为版本差异，不增加组织安装或公开市场发布范围。[版本](https://github.com/makecindy/cindy/releases/tag/v0.1.124)、[发布版安装规则](https://github.com/makecindy/cindy/blob/a5bd13c69b9f984ebee5fe32c737e489b6ab47dc/apps/desktop/resources/system-skills/cindy-plugin-creator/references/plugin-packaging.md)。

首版以 0.1.124 为支持下限，不宣称这是上游首次支持相关能力的版本。本机安装包的版本号与发布 tag 对上，不等于已经验证其运行行为。设计核对环境没有 Cindy Forge 工具，尚未验证打包；实现时不能将 ZIP 改名冒充已经通过 Forge 校验的插件包。

### 固定实现约束

- 首版使用一位 Cindy 平台说话者，复用现有平台默认配置和编辑器。没有工作目录就不按项目分声，不再访问数据库补工作目录。
- 插件源码只有身份清单、浏览器入口和 Node worker。浏览器入口常驻接 hook；worker 按需启动、空闲 30 秒由 Cindy 回收，不再派生子进程。只声明出口 hook 与 Node 能力，不申请文件槽、网络代理、工具调用或模型能力。
- 默认目标固定为 Sonori 当前日常入口 `127.0.0.1:9876`。这是已有本机服务协议，不是某台机器的地址。worker 从运行时 `os.homedir()` 定位 `Library/Application Support/Sonori/hook-token`，只读 Sonori 自己的接入令牌，不读 Cindy、Claude、Codex 的凭据或配置。拒绝软链、非常规文件及不合规令牌；读取上限与 `HookToken.read` 一致。令牌不经过浏览器入口、不写插件包、不写错误消息。
- QA 端口和令牌路径只通过测试调用时的依赖注入指定；Cindy 事件不能控制 URL、端口、令牌路径或任意本地文件。生产默认不读取自定义环境变量，也不追随 HTTP 重定向。
- worker 接受一个固定方法 `sonori/report`。参数为协议版本、session ID、delivery ID、正文、事件时间；不接受 shell 命令、文件路径或任意 HTTP 参数。请求体使用 Content-Length，符合现有 HTTP 接收器，不使用 chunked 编码。
- 一次投递总截止 2 秒，包含令牌读取与网络请求；插件等待 Node RPC 的截止 3 秒，最终一定回 `allow`。不无限排队：浏览器入口最多保留 4 个在途投递，超出的回报当场放行并记录 `busy`；这些上限用于限制资源占用，不作为性能承诺。
- `delivery_id` 原样取 hook ID；只保证同次投递身份，不声称跨宿主重发去重。协议保留 `session_id` 并校验非空和长度；上游账号切换后的 session ID 复用须进入宿主验证，若实际存在冲突则不发布，不能临时用正文哈希掩盖。
- 首版不重试、不补播、不缓存正文。重复的相同事件可以由现有 Inbox 去重；同 ID 不同正文沿用冲突拒绝。插件结果不得返回正文或令牌。
- 接收最大值同时遵守三个实际限制：Cindy RPC 参数 JSON 256 KiB、Sonori HTTP body 512 KiB、Sonori 文本 256 KiB。先序列化检查 RPC 总字节，不能只检查字符数，也不静默截断。
- 安装提示为“在 Cindy 导入 Sonori 插件”，不显示“已安装”。Sonori 不扫描 Cindy 安装库，不自动写入插件。启用但尚无本进程回报时显示“等待 Cindy 回报”，首次收到后沿用已有收到回报状态。重启后不声称插件被卸载。

### 文件清单与执行顺序

以下文件路径相对于仓库根目录。没有删除产品文件的计划；不修改 Cindy 源码。测试文件按行为分工，不复制已有通用 HTTP 测试。

| 顺序 | 文件 | 操作与理由 |
| --- | --- | --- |
| 1 | `plugins/cindy/ghost.json` | 新建插件身份清单；稳定 ID `sonori-reports`，声明上述 hook、Node worker、版本下限和默认图标策略，不申请无关能力。按发布版 schema v3 校验必填字段。 |
| 2 | `plugins/cindy/main.js` | 新建唯一出口事件入口；严格校验事件，限制在途数量，调用 worker，在所有分支与异常后仅回 allow；无正文持久化。 |
| 3 | `plugins/cindy/node/worker.cjs` | 新建标准库 JSON-RPC stdio 桥接；只处理固定方法，校验参数、只读令牌、发送一次 HTTP、收敛超时。导出可注入传输配置的测试函数；作为入口启动时仅使用生产配置，不能让 RPC 参数启用测试配置。 |
| 4 | `Sources/SonoriCore/CindyHook.swift` | 新建 Cindy 专用载荷解码器；验证协议版本、类型、ID、时间及字节上限，生成 finished 的 HookCompletion；不复用一个假装是 Claude 的 Stop 事件。 |
| 5 | `Sources/SonoriCore/HookIngest.swift` | 在 HookPayload.decode 中按 Cindy 来源分派到 CindyHook；后续 receive、admit、去重与入队保持单一所有者。 |
| 6 | `Sources/SonoriCore/Platform.swift` | 注册 Cindy，requiresOptIn 为 true，speakerPolicy 为 platform；不改变其他来源默认值。 |
| 7 | `Sources/SonoriApp/PlatformLink.swift` | 增加明确的外部插件等待状态，正确参与列表、下一步和菜单空状态；不能落入“只读监听”或“安装 Hook 文件”的现有分支。无需读取 Cindy 私有安装状态。 |
| 8 | `Sources/SonoriApp/SourceSettingsView.swift` | 增加 Cindy 的简短接入说明，使用已有平台开关与说话者编辑器；提供可读的导入步骤，不调用 HookInstaller 写配置。 |
| 9 | `Tests/SonoriCoreTests/Fixtures/cindy/completions.json` | 新建合成事件及预期映射，供 JS 与 Swift 共读；含合法、重复、同文不同 ID、异常类型等。正文和身份全部虚构，超长输入由测试生成。 |
| 10 | `Tests/SonoriCoreTests/CindyHookTests.swift` | 新增解码及真实 Inbox 行为测试：默认关闭、启用、重复、冲突、并发会话身份与协议拒收；复用临时存储和内存配置。 |
| 11 | `Tests/SonoriAppTests/LineupSidebarLayoutTests.swift` | 扩展来源状态行为检查，证明 Cindy 不显示为只读监听、不出现自动安装 Hook 动作，启用后等待与已接收状态正确。 |
| 12 | `scripts/test-cindy-plugin.cjs` | 新建 Node 内置测试：在隔离 VM 中运行真实 main.js，调用真实 worker 函数并以本机临时 HTTP 服务接收；检查失败放行、请求内容、并发上限、超时、重定向不跟随、秘密不回传和句柄清理。网络层用真实本机 socket，Cindy API 边界用最小替身。 |
| 13 | `scripts/check` | 接入 Node 插件测试；继承现有 swift build/test 与脚本检查。缺 Node 报缺失，不安装依赖。 |
| 14 | `scripts/app-lifecycle.py` | 为已有隔离实例增加 `--preview hook`，配套测试端口、临时 token 文件和 pipeline fixture 选项；强制临时目录与成对参数，不暴露任意 App 参数。保留独占锁、父进程跟随及时间上限。 |
| 15 | `scripts/test-app-lifecycle.py` | 增加 hook 预览参数与清理行为回归，防止误启日常端口、真实数据目录或退出后遗留 QA。 |
| 16 | `scripts/verify-cindy.py` | 新建有限时长的隔离链路验证入口：生成临时令牌/事件，调用 lifecycle，等待接收器就绪，再驱动真实 worker 投递并核对 hook-preview-status；失败或完成统一退出清理。只测合成正文，报告阶段结果和 skipped 原因。 |
| 17 | `docs/INSTALL.md` | 增加 Cindy 个人插件导入、启用、停用步骤；说明需要 Sonori 运行、只播新回报、不自动补送；未验证的包格式/宿主行为不得写成成功步骤。 |
| 18 | `docs/DECISIONS.md` | 简短记录已选 A、平台说话者、内存转发、无重试与事件 ID 的边界；不存本轮研究流水账。 |
| 19 | `docs/HANDOFF.md` | 实现交付时记录真实状态和下一步，保持 80 行内；确需用户验收时只在此写明防什么、已有证据、必须人做的原因和预计时间。 |
| 20 | `progress/progress.json`、`progress/index.html` | 实现交付时依 progress-page 技能更新同源状态并生成 HTML；分别记录实现、自动验证、宿主验证和发布状态，不将本设计记成完成实现。 |

`Package.swift` 已自动发现 Swift 文件且复制 Fixtures，无需为本方案改包结构。现有音频模块、摘要模块、HookHTTP 与 HookToken 不计划修改；使用它们的现有契约。当前默认平台图标能显示未知平台注册项，无需额外设计品牌资源。若实现发现新的必要消费者，先补文件清单再改，不顺带重构无关平台。

### 自验证命令与通过条件

下列新增命令是实施目标，当前尚不存在或尚不支持这些参数。

1. **回退证明。** 先添加 Cindy 接收行为测试，确认当前版本在未知来源/无解码器处失败；插件测试须能在删除事件转发、超时放行或鉴权处理时失败。不得以故意编译失败作为行为回归证据。完成对应实现后记录同一测试通过。
2. **统一离线门禁：** `scripts/check`。只运行这一个入口，不再列出其内部 swift 和 Node 命令作为额外门禁。测试 fixture 不触及用户真实数据，所有本机测试服务有截止时间并由 finally 清理。
3. **构建隔离 App：** `bash scripts/build-app.sh`，只生成当前工作区 dist/Sonori.app，不安装、不替换日常 App。
4. **真实接收器链路：** `python3 scripts/verify-cindy.py --app dist/Sonori.app`。目标是一次不超过 60 秒的有限验证：开启隔离 Cindy 来源，投递唯一事件、同 ID 重复、同文不同 ID、关闭后事件；读取 processID 匹配的报告，核对入箱数量、来源、去重结果及拒收。默认使用 pipeline fixture，输出必须注明“合成音频/模型，不代表真实服务或听感”。不得将已停用来源的 403 解释为连接损坏。
5. **生命周期：** verify 退出后核对本轮 QA 与 worker 已结束、测试端口已释放、临时正文及令牌目录已清理。check 中的生命周期回归负责异常路径，正常验证不额外多轮压测。
6. **进度一致性：** 实现交付时运行 `python3 progress/progress.py render` 和 `python3 progress/progress.py check`；需要当前 GitHub 状态时按项目规则 refresh/--live。

现有 `scripts/test-hook-cli.py` 直接用 open 启动副本，不拿它充当本轮推荐入口，也不扩展它。新验证器通过 lifecycle 统一启动，复用 App 已有 hook preview 的状态输出与 pipeline fixture。

### 插件包与真实宿主验证

源码在版本库内维护；`.cindy` 包、验收日志、截图放构建产物或临时目录，不提交。使用目标 Cindy 版本的 `ghost_forge_pack` 校验并打包，核对结果身份、版本及权限。打包不是安装；本任务仍是设计，项目也禁止代理自行安装软件/App，故不调用 install，不修改日常 Cindy 的插件库。

真正宣称 Cindy 支持可交付前，需要在获准的隔离宿主中确认：插件能装载并收到实际出口事件；Claude Code、Codex 及拟宣称支持的其他引擎分别覆盖正常结束与取消/失败；与已有 Sonori 引擎来源没有双播；停用或 worker 出错不改变 Cindy 回复。只运行覆盖这些语义的短任务，不做长时间压测。若没有隔离装载条件，明确停在“实现和离线/QA 检查通过，Cindy 宿主未验证”，不能宣称发布完成。

当前缺少 Forge 工具及真实宿主验收条件，不阻止后续源码实现，但会阻止宣称插件已打包、已安装或端到端验收完成。可在 Cindy 自身可用的 Forge 环境中执行打包，不能凭此代替宿主运行检查。

### 完成与回退

一个功能 PR 包含插件、Sonori 接入、必要测试及当前文档，遵守项目最多两个开放 PR、只 squash 合并的约定。PR 写清先失败后通过的行为证据、真实环境实际运行内容及未覆盖项。若非测试代码预计超出项目约定规模，先缩小实现而非加入通用插件框架。

关闭 Sonori 的 Cindy 来源即停止入箱；在 Cindy 停用本插件即停止发送。不改原有引擎来源、不删除会话数据、不轮换共享 hook 令牌来卸载单个插件。版本回退后未知 Cindy 来源被明确拒收，插件仍回 allow。

技术验收完成条件是：离线门禁和有限 QA 检查通过、包校验及目标宿主证据齐全、已知接口边界被如实说明。没有真实语音供应商测试时，只报告接入链路通过，不补造人耳验收结论。

## 设计交付边界

本设计已批准。实现按上文文件清单和行为验证推进，交付时分别报告源码、离线检查、QA、插件包与真实宿主验收。未验证项仍是发布前条件；本设计不构成已经支持 Cindy 的声明。

本文与用户已批准的范围、路线及自验证要求一致；没有未解决的架构取舍。完成实现后，将仍有效的约束收敛到现行代码与 DECISIONS，按仓库约定移除已执行完毕的计划，不长期保留为历史报告。

*Drafted with EGM*
