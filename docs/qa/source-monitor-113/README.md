# #113 文件来源监控深化

2026-10-15。受验实现 `237532f`，基线为同步最新主线后的 `8185be2`；没有安装或合并 PR。当前工作区原有 AGENTS.md 修改未纳入交付。

## 改动与验收入口

`FileSourceMonitor` 独占来源发现、确认接入、开关、轮询、基线、退避、代际失效与瞬态缓存。它依赖 InboxStore 和既有读取 adapter，不创建窗口、播放器或凭据对象。AppModel 负责界面观察转发、计时驱动、音色可用性与 Yobiru 人工确认；Hook 接收保持独立。持久化格式、原子批量收件和去重由原有 InboxStore 保持。

来源行为测试迁到监控 interface；声音身份展示、原生文件选择器、性能预算和多来源应用链仍保留 AppModel 集成检查。不是只拆文件，也没有两套并存的轮询实现。

## 回退测试：先失败后通过

| 回归 | 修前实测 | 修后 |
|---|---|---|
| `testDisableAndReenableDuringRestartBaselineKeepsNextReceiptSilent` | 重启基线指纹读取期间停用、重开后，下一轮报告数为 1，预期 2；旧基线使新回报暂时漏读 | 2 条回报且队列为空，停用期间回报静默补收 |
| `testDisablingSourceStopsRemainingBatchedFingerprints` | 停用后仍读下一连接元数据，累计 4 次，预期 3 | 累计 3 次；取消余下指纹批次 |

首条先在原 AppModel 路径失败，修后再迁到 FileSourceMonitor；第二条先对提取后的未修实现失败。额外在 Codex 增量尾读后校验取消、代际、启用和连接状态，避免迟到结果继续读取正文。保留读取阶段停用、归档追踪、身份变化、恢复静默与 Cursor settling 的既有回归。

## 自动化结果

- `swift build`：通过。
- `swift test`：355 通过、8 跳过、0 失败。XCTest Core 169（3 跳过），App 136（5 跳过）；Swift Testing 58。主线新增 ZCode 登录额度检查也包含在本轮编译与离线测试中。
- 300 个来源、30 次轮询合成预算：CPU 0.176581 秒，p95 0.006109 秒；正文读取仍为初始 300 次，没有额外重读。该数字不是用户真实数据的性能结论。
- 批量冲突原子性、重复不重写及 20,000 条物理追加 fixture 检查通过，未改变存储实现。
- `bash scripts/build-app.sh`：release 构建、ad-hoc 签名与验签通过。旧注册收尾返回 `-10814` 告警；随后用现有生命周期注销函数处理，并只读核实当前 dist 包的注册路径不存在。
- 受验二进制 SHA-256：`2813006fcf3d7008243b759c6abf7be07c8e8485b6550971883be7aa813c7aba`。

## 本机隔离运行

通过 `python3 scripts/app-lifecycle.py run --preview lineup` 启动独立 QA 包，使用内存凭据和临时来源 fixture。最终 PID **92191**，verification domain **SonoriUISmoke-5E3A5523-24DF-4B3B-8E29-C1B7E0C50D34**；报告与本次 PID、目录标记对应。

原生检查 **47 通过、1 跳过、0 失败**，见 [本次原生报告](native-smoke.json)。来源发现自动接入、首次静默、开关停收、恢复静默、断开停收、关闭发现清空候选均通过。结束时通过生命周期包装进程退出，确认本轮临时数据目录已清理。

`searchShortcutFocusesText` 跳过原因：宿主未授予前台或 keyWindow，无法验证键盘／焦点行为。跳过不算通过；本次不修改快捷键。

## 审阅与未覆盖项

规范轴：实现静态审阅未发现运行时阻塞；指出需补齐 HANDOFF/DECISIONS，已随本记录补齐。需求轴：对照 #113，零发现。审阅基点 `8185be2`，实现提交 `237532f`。

8 项测试按既有 opt-in 条件跳过：真实 Antigravity、Bot cache、Yobiru 收据、Bot 重启复读、真实 Codex，以及三项会发声的原生/模拟朗读检查。未在真实环境验证用户来源、线上模型、真实音频或人耳听感；未读取真实来源目录或凭据，未安装 App，未更改现有生产数据与配置。没有视觉改动，本轮未做新的屏幕截图验收。
