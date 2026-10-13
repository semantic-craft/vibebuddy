# SONORI-STATUS-PANEL-1

基线 main `9b3a61463a6370c63cbaffdd2ef59f94813f38a6`（PR #84 已合并），分支 `codex/sonori-status-panel-1`。来源为入口重新核实的用户 2026-10-14 03:05:45 状态面板目标，tracked request `5f1824bc748d5462`。交付 PR，不合并、不替换安装。

## 面板与证据语义

设置增加「状态」，分「本机与保活」「接收与桥接」「模型与执行」。沿用 Pearl 原生材质、SwiftUI GroupBox、DisclosureGroup、系统字体及项目 Theme；橙色警告图标与“不一致”文字同时传意，未知用问号和“未知”，配置事实标“已观察”，不标成健康。

每项提供 `actual`、`expected`、`fixHint`、`evidence`、`state`。缺少证据就显示未知：不把缺失心跳当作睡眠，不把配置、App 存在或入口 UUID 合法当作运行健康，不把本机视角当作远端视角。

| 链路 | 实现的证据 | 没有证明的部分 |
| --- | --- | --- |
| Mac 电源/睡眠 | IOPowerSources；本进程观察到的 NSWorkspace 睡眠/唤醒事件 | 进程未运行期间的睡眠历史 |
| 锁屏 | 启动后的屏幕锁定/解锁分布式通知；初始未知 | 该通知是事件观察，不是持续、可靠的当前锁屏探针 |
| 系统断言 | IOPMCopyAssertionsStatus 聚合值 | 不导出外部进程身份，不据此推断外部会话归属 |
| Amphetamine | 注册 App 是否存在；5.3.2 接口已静态核对 | 不请求 Apple Events，不查询或接管实际会话 |
| Yobiru 本机 | 已有 Sonori 适配器的配置连接/最近可读/失败计数；面板不追加正文读取 | 不代表 receiver 服务健康或远端已收到 |
| Yobiru 远端、tailnet/DERP | 独立未知项，写明需要哪一端证据 | 本批未执行网络探针，也没有远端采样 |
| Wake 限流 | 配置 `wake_rate`，按发送者与 agent 的 now/hour 解释 | 仅配额，不推断当前实际命中限流 |
| Helios 桥接/入口 | 只验证入口 UUID 形状；桥接 backlog 只读 SQL COUNT | 入口实际运行、外部写锁持有者均不推断 |
| Sonori 写锁/队列 | StoreLease 成功结果、当前队列计数；达到 10 条上限显示橙色 | 队列为空不证明外部所有任务完成 |
| Codex 权限 | 明确未知，不读取真实会话或 Codex 配置 | Full access 等实际会话权限需该执行会话证明 |
| Magpie 兜底 | 固定 subscription-fallback 组的公开模型类别和配置顺序 | 不宣称当前使用该路由或真实故障切换成功 |

## 只读配置与隐私边界

本机配置观察默认关闭，用户打开后每 30 秒在后台读取固定白名单：`.tailmsg/config.json`、`.tailmsg/codex-bridge.json`、`.config/magpie/providers.json`。单文件最多 1 MiB，拒绝符号链接和非普通文件。JSON 输出不含路径、agent 名称、主机/IP、会话 ID、密钥或原始配置。入口、模型成员、poll/reply 标志等相关配置摘要仅留内存，用于检测变化；文件只记录“本进程检测到 N 次变化”。这不是全部配置修改次数。

桥接队列只允许固定 `.tailmsg/codex-bridge/bridge.sqlite3`，且配置 home 必须匹配；使用 `mode=ro&immutable=1` 和固定 `COUNT` 查询 pending/retry/uncertain。32 MiB 上限，50 ms busy timeout、100,000 VM 指令预算。检测到 WAL、journal、schema 不符、读前后 revision 变化或查询失败则未知；不打开消息文件、不读正文、不创建 SQLite sidecar、不竞争写锁。10 条是面板积压提醒阈值，不是 Yobiru 协议失败界限。

本轮在宿主只核对了必要配置字段的形状和非秘密数值、公开插件源码及 Amphetamine 字典。没有读取 Yobiru inbox 正文、真实 Codex 会话、密钥文件或远端数据；真实配置未复制进 QA。

## 安全保活与 Amphetamine 取舍

已核实安装的 `/Applications/Amphetamine.app` 为 **5.3.2**，bundle ID `com.if.Amphetamine`，本机 `Contents/Resources/Amphetamine.sdef` 提供 session is active、start new session、end session、session time remaining。字典明确 start 会结束已有会话（含 Trigger），end 也会结束当前会话；没有会话所有权 token。即便先观察“无会话”再 start，期间也可能出现外部会话，之后也无法证明未被替换。

因此实现不发送任何 Amphetamine start/end 或其他 Apple Events，也不弹出或代点 TCC。产品采用独立 `PreventUserIdleSystemSleep` IOPMAssertion：

- 默认关闭；只有产品开关开启且存在本地待播/播报活动，或用户手动确认外部任务仍在运行，才创建。
- 不从 Codex 进程存在、近期会话或缺少完成消息推断外部任务仍活跃。手动活动标志不跨启动保存。
- 全部已知活动结束后等待 120 秒；期间重新活跃取消释放计划。关闭开关立即释放自己的 ID；退出也释放。获取失败每 60 秒重试，释放失败保留拥有记录并显示操作失败。
- 不阻止显示器休眠或用户主动睡眠；不结束任何外部会话/断言。外部 Amphetamine 更换会话不影响 Sonori 自己的 assertion ID。

这是可证明不碰外部会话的系统断言方案，不是 Apple Events 拒绝后的绕过路径。真实 assertion、电源事件及人耳提示音未验收；本轮所有产品操作与截图均在隔离 mock 中完成。

## 提示、JSON 与导出

提示音默认关闭。状态连续稳定 5 秒才入账，初次观察静音，变化提示最多每 60 秒一次，勿扰/正在播报/隔离模式均不发声。不朗读配置内容。

`<Sonori 数据目录>/status/status.json` 原子替换，仅内容变化写入，最多 32 个当前项、64 条历史状态记录、128 KiB。文件权限 0600。`changedAt` 是变化时间，不是心跳或活性证明。写入失败保留 UI 并重试，不把失败写入当作成功记录。

「导出台账」通过原生保存面板生成 Markdown，包含规则—原因/实际—证据—建议—Seen N×。Seen 仅统计本次进程实际记录到该状态的次数，重复采样不增加；不读取旧账本来臆造计数，不自动修改真实 LESSONS。重启开始新一轮观察，用户可导出保存历史。

## 验证

- `swift test`：289 项，281 通过、8 项真实来源或可听音频 opt-in 跳过、0 失败。
- 新增 5 项 Core 回归：拥有 ID 与 120 秒宽限/重激活/关闭/失败；防抖和提示冷却；不变不写、Seen 实际计数及 64 条界限；白名单投影、秘密哨兵排除、入口变化检测/软链拒绝；SQLite 只读计数、文件不变及 WAL 拒绝。另有 1 项隔离 Dashboard 回归，确保配置开关开启仍使用 fixture，保活仅 mock。
- `bash scripts/check-performance.sh` 通过；2 万条收件及物理追加零丢失、CPU/p95/写入门禁均保持。数值见 [测试摘要](test-results.txt)。本批没有声称新增面板降低 CPU 或系统唤醒。
- `check-design.sh` 与差异检查通过；最终 release 构建、ad-hoc 签名通过。
- 最终构建 PID 77980 的真实窗口截图：[浅色](status-light.png)、[深色](status-dark.png)、[展开链路证据](status-chain-dark.png)。通过 CUA 原生窗口截图保存，并重新打开 PNG 检查；仅改变本隔离 App 的外观，未改变系统外观。弃用了不能完整捕获 SwiftUI 图层的 AppKit 视图缓存截图。
- [JSON 合成台账](status-fixture.json) 有 16 个当前项和 16 条已观察记录，已核对 actual/expected/fixHint/evidence/state 字段；[Markdown 导出](sonori-status.md) 已通过 PID 24178 的原生保存面板实际保存并检查内容。只有合成状态，没有真实正文、密钥或会话标识。
- 早一版 PID 24178 烟测 48/48；最终构建 PID 77980 的检查为 47/48，搜索焦点失败。该轮检查期间操作了设置窗口，可能造成焦点干扰，保留原始结果；随后保持界面不操作，PID 81134 复测 **48/48 通过、0 跳过**；[原始结果](smoke-81134.json)。两轮隔离进程均已退出，生成 App 注册清理通过。

未验证：真实 Apple Events/TCC（设计不请求）、真实 IOPMAssertion 及睡眠/锁屏事件、提示音人耳、真实网络/远端、真实 Codex 权限、真实 Magpie failover。未知项是明确实现边界，不作为通过项。
