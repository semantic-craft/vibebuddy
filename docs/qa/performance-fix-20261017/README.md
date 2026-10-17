# 真实性能超限定位与修复（2026-10-17）

**结果：轮询和主线程卡顿的已定位热点已修复并在本轮真实窗口通过；暖机后未复现持续内存增长，启动以来增长警告仍保留，三项联合门禁未全部通过。**

本轮沿用日常安装、真实来源及原阈值，修复轮询与主线程的已定位热点。此前验收记录仍见[原轮次](../performance-live-20261017/README.md)。不合并 PR #162，不关闭 #9。

## 定位与改动

- 原进程的原生健康读数：轮询 p95 585.1 ms，近一小时主线程卡顿 57 次；内存增长 9.4 MiB，已回到 50 MiB 阈值内。后续读数会随真实来源活动、滚动窗口变化，不能当作固定负载基准。
- 60 秒原生调用栈采样在主线程看到 `LineupWall.members → AppModel.refreshLineupCache → LineupCatalog.displayName → scopeLabel`。旧实现按每个同名会话重复整理全组账号与后缀冲突。改为按完整组一次计算并保留账号/工作区、来源和唯一后缀。
- 后台轮询热点是 `BotCacheSource.context/fingerprint → contentsOfDirectory → decodeKey`。已选 transcript 已包含账号，名册标准文件名可以直接编码得到；现在先访问这个文件，仅非标准名称走旧查找分支。保留账号隔离、名册身份检查及读前/读后指纹校验。
- 没有修改轮询间隔、活跃分层、100 ms p95、250 ms 单次卡顿、5 次窗口卡顿或 50 MiB 增长阈值，也没有改健康采样基线。

## 红绿回归

| 回归 | 修改前 | 修改后 |
|---|---|---|
| 600 个同名会话、2000 条 fixture 回报，一次主线程显示名刷新 | 372.1 ms，超过既有 250 ms，失败 | 24.3 ms；全量测试中 23.0 ms，600 个显示名仍唯一 |
| 已选 transcript/名册文件可读、父目录仅可穿越 | 指纹变 unsupported，读取抛权限错误 | 指纹与正文读取成功；不依赖列出其他账号文件 |

[全量 495 项](test-summary.json)，10 项条件跳过、0 失败；相关定向回归 14 项、1 项条件跳过、0 失败。`bash scripts/build-app.sh` release 构建及严格验签通过；构建后的注册清理首次报告未注册 `-10814`，安装入口后续正常完成候选注销，不影响安装哈希。新增测试不读真实凭据或代理数据。保留[定位前采样摘要](profile-summary.json)与[修后采样摘要](after-profile-summary.json)，原始符号栈只存私有验收目录，采样数不可当作严格耗时比例。

## 实际安装与数据保护

源码行为提交 `09e0ae051ffe4c323143d3a6780ee92b519ecdfd`，普通 release 0.5.0 (6)，固定 Apple Development 身份和 Team `LQAVR62TK2`。安装前严格验签，正常退出日常实例后备份完整 Sonori 目录、偏好与 App ZIP，校验 manifest、ZIP 和 SQLite；未导出钥匙串。[备份摘要](backup-summary.json)、[候选](candidate.json)、[安装回读](installation.json)。

本轮备份在 `~/Library/Application Support/Sonori-Acceptance/performance-fix-20261017T094842Z/before-install/`，父目录 0700、备份文件 0400；原轮次 0.4.1 恢复材料仍保留。使用统一安装入口 preview → apply，安装二进制 SHA-256 `c887126f04ed8b09e74d7b9765edf57614ff6ebb5932b618eac7a7487aa8b0b8` 与已签候选一致，无 `DevelopmentEnvironment.plist`，不加载开发凭据。不是公证发行或 GitHub Release。

重启后历史少 31 条，逐项确认均为 `grok-bot-cache`、非实时、来源时间已超过 30 天且旧 receivedAt 晚于 occurredAt。`InboxStore` 原有启动折叠将日期改回来源时间，原有 30 天保留规则随后清理；不是此次性能改动新增的丢失。31 条完整数据仍在升级前备份。[逐项归因结果](retention-comparison.json)。不能宣称本轮所有旧 ID 均不变。原 10 条队列的完整内容/顺序和暂停状态另行逐值比较；不恢复、清空或跳过它们。

## 同条件真实复验

同一 Mac、同一实际安装路径和配置，正常监控真实来源；未使用 smoke/installation-check、来源 fixture、缩减连接或切换凭据。更新前后约 1125 个连接、1723/1724 个档案，实际数据自然增长；旧进程最大存储同标题组 473 个。阵容与状态窗口开启，旧积压持续暂停。数据保留规则造成的 31 条历史差异已单列；这不是冻结全机负载的实验。旧五分钟窗口前段与构建重叠，CPU 比较只作本轮观察，不能换算为保证的加速比或能耗结论。

旧进程真实原生 p95 从 585.1 ms 随活动和 120 轮窗口下降，停止前已到 77.2 ms；同一旧进程一小时卡顿为 57–63 次。保留[定位起点](before-health-ax.txt)和[停止前读数](before-final-health-ax.txt)，不只选高值作宣传。修复还必须同时有行为回归、调用栈与更新后的真实观察支持。

独立旧进程五分钟窗口：footprint 133.00→132.61 MiB（-0.39 MiB），单核 CPU 平均 8.54%，中断唤醒 9673、package idle 21。见[样本](before-resource-window.json)、[汇总](before-resource-window-summary.json)。它与旧进程近一小时增长 9.4→0.8 MiB 共同说明：原轮次启动/操作期的 94 MiB 增长不能单凭一次增幅归因为持续泄漏。

更新后原生首个窗口：p95 68.1 ms、主线程卡顿 0；首次打开阵容/设置后 footprint 107.6 MiB、启动以来增长 65.5 MiB。近 4 分钟读数为 p95 71.6 ms、卡顿 0、footprint 116.4 MiB、增长 74.4 MiB。[启动窗口](after-startup-health-ax.txt)、[首次 UI 窗口](after-first-ui-window-health-ax.txt)。**启动以来的内存增长警告仍真实存在，未通过该项门禁；没有更换基线、屏蔽警告或放宽 50 MiB。** 暖机后的独立增量与后续观测在下文单列。


复现本轮代码门禁（非 login shell、不加载凭据）：

```sh
env -u SONORI_DEVELOPMENT_CREDENTIALS swift test --filter 'testDuplicateSessionTitleRefreshStaysWithinMainThreadStallBudget|testSelectedCacheCanReadWithDirectoryTraversalOnly'
env -u SONORI_DEVELOPMENT_CREDENTIALS swift test
env -u SONORI_DEVELOPMENT_CREDENTIALS bash scripts/build-app.sh
```

两项新增回归[原始失败/通过摘录](red-green.txt)。真实检查使用原生健康页和内核 `rusage_info_v4`，与代码门禁分层；原生 `sample <PID> 60 5` 的 inclusive 栈样本只用于定位，不能当作延迟或 CPU 占比。


首个暖机后五分钟（启动后第 5–10 分钟）在相同真实来源与暂停队列下，footprint **118.89→111.05 MiB，下降 7.84 MiB**；期间峰值 126.64 MiB，单核 CPU 3.58%，中断唤醒 8668、package idle 68。见[五分钟样本](after-warm-first-5min.json)、[汇总](after-warm-first-5min-summary.json)。旧暖机窗口 CPU 8.54% 与新窗 3.58% 是观测值，不是冻结来源/全机负载的严格 A/B；不能据此宣称续航或唤醒优化通过。

随后原生近 9 分钟采样：p95 **61.4 ms**，>250 ms 主线程卡顿 **0 次**，footprint 111.1 MiB；启动以来增长 **69.1 MiB**，原健康警告仍在。[原生读数](after-10min-health-ax.txt)、[截图](after-10min-health.png)。因此，轮询/卡顿在该真实观察窗通过，**三项联合门禁仍会因内存启动增幅失败**。暖机后的下降支持“一次启动/首次 UI 开销占主要部分”，不构成排除一切泄漏或一小时常驻已通过的证明。


完整独立资源观察 900.17 秒、31 样本；第 5–15 分钟 footprint **118.89→113.47 MiB，下降 5.42 MiB**，最后五分钟为 **111.05→113.47 MiB，增加 2.42 MiB**。暖机十分钟单核 CPU 平均 3.77%，中断唤醒 17624、package idle 116；没有足够依据换算成独立能耗结论。[完整样本](after-resource-window.json)、[完整汇总](after-resource-window-summary.json)、[暖机十分钟](after-warm-10min-summary.json)、[末五分钟](after-warm-second-5min-summary.json)。不是压缩一天的门禁，未添加产品采样或自动清队列动作。

最后原生近 16 分钟：**p95 74.8 ms、卡顿 0 次**，连接仍为 1125、待播仍为 10；启动增长 **69.1 MiB** 仍报警。[最终原生读数](after-final-health-ax.txt)、[截图](after-final-health.png)、[未改阈值的联合检查](health-gate-results.json)。重放 `python3 check-health.py after-final-health-ax.txt` 会因 `memoryGrowthMiB` 返回 exit 1，不能把“内存持续增长未复现”写成“所有原生预警已通过”。新进程只观察该短窗口，未完成一小时或独立泄漏分配追踪。


## 更新后凭据与最终状态

性能采样结束后，原生 Gemini `gemini-3.8-flash` 文本面板密钥留空，固定“连接并测试”实际收到摘要；未输入/导出 key，工具未观察到系统钥匙串授权弹窗。[更新后原凭据请求](after-upgrade-summary-ui.txt)。前后 App designated requirement 相同，凭据实现未被本轮性能补丁改动，[签名连续性](signature-continuity.json)只作独立一层，实际请求另列。没有重复全部八家请求或新增人耳验收。

该首次文本请求之后，原生近 18 分钟 p95 81.2 ms、卡顿仍为 0；footprint 122.6 MiB、启动以来增长 80.5 MiB。见[服务请求后的健康读数](after-service-health-ax.txt)。这段发生在十五分钟资源窗口之后，新增首次网络/服务开销不混进前面的暖机统计；原生内存预警继续保留。

[最终数据库回读](final-state.json)：2666 条回报（热 2000、冷 666）、1728 个档案、1125 个连接，完整性 ok。对照更新前 2684 条为清理 31 条并自然新增 13 条；无未解释的旧 ID 缺失。原 10 条队列内容与顺序、paused=true、来源偏好/摘要/安静时段及所有旧档案的声音/朗读选择保持。

连接身份和顺序全相同，但并非整个连接 JSON 逐字不变：自然运行中一个 Codex 会话移入原客户端归档，Sonori 按既有跟随规则更新其 path 并补 createdAt；未增加/删除连接或改账号身份。见[连接差异归因](connection-comparison.json)。运行中只有日常安装 PID 14056；候选和安装哈希再次一致，临时 profiler/探针已结束，未操作原队列、不改系统保活、来源或登录项。

- **回退测试：** 两项新增行为回归有修前失败、修后通过及全量结果；不新增重复循环、压缩 24 小时门禁或实现细节测试。
- **真实使用：** 更新固定签名的实际安装，使用原来源、数据、阵容/设置窗口与暂停队列完成 15 分钟独立资源观察及原生分钟采样；更新后原 Gemini 凭据固定请求成功。内存增长三项联合门禁仍有失败，未标全部通过。
- **未跑到：** 新代码一小时以上常驻、独立能耗/续航、专门分配追踪、所有真实来源重复受控投递及完整播报；真实凭据保存/删除与拒绝授权，原日常 10 条播放和新听感均未动。原因是本轮聚焦已定位性能热点、保留队列/凭据及有限自然观察；其余既有未验边界仍见前轮 QA。恢复覆盖没有实际演练，恢复前须保留当前新数据并核对格式。

代码提交 `09e0ae0`，证据文档后续单独提交。PR #162 与 #9 保持开放，未合并或发布。
