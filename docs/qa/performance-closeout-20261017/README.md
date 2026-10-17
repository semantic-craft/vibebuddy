# 性能收尾 #159–#161（2026-10-17）

首轮受验代码提交：`b3c4188`，基线 `cc6f908`；首轮后的文档提交 `2e0d60d` 不改可执行代码。PR #162 同日审查补丁代码为 `32c5c0c`，见下文的第二轮验证；两轮证据不可混用。

用户授权：发布三张互不阻塞的工单，按健康统计、冷区未读、凭据写入顺序实现；验证后开 PR。**不合并、不安装；真实环境验收留后续。**

后续准备材料：[真实环境验收顺序与执行手册](live-acceptance-plan.md)、[可复制的验收记录模板](live-acceptance-record-template.md)。2026-10-17 后续核实未发现新审阅意见；本轮仅整理文档并检查差异/链接，未重跑测试、安装或执行真实验收。旧审阅线程状态与既有证据绑定见手册；以下测试与原生报告仍对应原轮次。

用户再后续授权真实验收后，已备份并更新本机；实际结果和三项真实性能超限独立记在[真实安装与验收](../performance-live-20261017/README.md)，不改写下方原轮次的未安装边界。

## 改动

- #159：数据库总量、热区、冷区及未读计数在 SQLite 写入器队列计算；统计合并待写热区/逐出记录并扣除重播冷行重叠，不提前 flush 两秒合并窗口。健康面板和 Markdown 使用总行数（与裁剪上限一致），失败显示不可用且不报告全部正常。数据库/WAL 字节口径保留。
- #160：历史未读数和按钮状态覆盖冷区，独立于当前分页/筛选；全部已读等待异步写入结果，失败可见并可重试；旧查询通过代际、store revision 和取消检查不覆盖新状态。
- #161：语音/文本凭据保存、删除和配置失败回滚挂起等待后台串行操作；读（含已有 ACL 修复）与写保持顺序。不能保证取消已经开始的 SecItem，因此写入不返回虚假的超时失败：超过 5 秒提示仍在等待，返回真实结果后才确认配置/缓存；阻止同服务商重复写。读取仍保留原 5 秒预算。文本凭据使用者 ZCode 额度设置同步迁移到异步调用。

## 回归：先失败，后通过

| 场景 | 红灯方式及结果 | 修后 |
|---|---|---|
| 冷区漏统计 | 原主线加测试：2000 热 + 1 冷，90% 阈值取 2001；总量、冷区文字、预警三个断言失败 | 面板/导出含总量 2001、冷区 1，触发预警；查询失败不显示健康正常 |
| 只有冷区未读 | 在新增展示接缝内临时回退为旧的热区统计；2 个测试出现 5 处断言失败 | 未读 1、按钮可用；失败不当零条、可重试；已读后重开库仍是 0 |
| 保存/删除阻塞 | 新的原始凭据替身接缝中，临时恢复 MainActor 同步写入（原实现的执行方式）；4 个测试共 11 处断言失败 | 主线程在写入仍挂起时推进；取消等待任务仍交付最终结果；重复写拒绝，随后删除胜出，失败后可以重试 |
| 统计破坏合并 | 本分支首版查询提前 drain；提交计数 2≠1、3≠2，两处失败 | 待写逐出/冷行重播计数与落盘后一致，读统计不增加提交次数 |

红灯日志：[健康](red-health.txt)、[未读](red-unread.txt)、[凭据](red-credentials.txt)、[合并窗口](red-coalescing.txt)。未读/凭据测试需要新注入接缝，所以采用本分支受控回退，不冒充原主线直接运行新 API。未新增性能长压测或仅验证源码字符串的测试。

## 本机验证

全部使用 non-login shell，移除 `SONORI_DEVELOPMENT_CREDENTIALS`；fixture、临时 SQLite、内存/注入凭据，不读取真实收件箱或钥匙串。

| 检查 | 结果 |
|---|---|
| `swift test` | exit 0；Core XCTest 217（4 跳过），App XCTest 205（6 跳过），Swift Testing 64 + 3；共 489 项、10 项既有条件跳过、0 失败。[摘要](tests.txt) |
| `bash scripts/check-performance.sh` | exit 0；写盘预算、既有长运行/来源行为门禁通过。fixture 读指纹仍为每分钟 200；不据此声称真实耗电改善。[摘要](performance.txt) |
| `bash scripts/build-app.sh` | exit 0，release/ad-hoc 包，签名校验通过。LaunchServices 注销出现 -10814 警告；验收后查询未发现本轮构建和两个 QA 包的注册残留。[构建摘要](build.txt)、[清理](cleanup.json) |
| 标准隔离 `app-lifecycle.py run --preview smoke` | PID 38232，46/46 passed，无 skipped；SIGTERM 后正常退出并回收。[原始报告](native-smoke.json) |

打包二进制 SHA-256：`2538c854d6cf67ba5e9f02481a0846d3b5d303c8252ee50d3a95c462b68262e3`。

## 隔离原生界面与数据库回读

通过生命周期模块创建独立 Sonori QA 包，使用 `--ui-smoke-test --lineup-preview --data-directory <临时合成目录>`；PID 17825。夹具只有 2000 条已读热行、1 条未读冷行，来源监控关闭、内存凭据。

1. 实际打开历史浮层：显示“未读 1 条”，“全部标为已读”按钮可用。[AX 记录](history-before.txt)
2. 仅在该临时 SQLite 上注入拒绝冷行 UPDATE 的触发器，点击按钮：显示“操作未保存…fixture write failure…请重试”，仍有 1 条未读。[AX 记录](history-write-failure.txt)
3. 删除测试触发器，再点击按钮：显示“未读 0 条”，按钮禁用，错误消失。[AX 记录](history-after.txt)
4. SQLite 独立回读：热 2000/未读 0，冷 1/未读 0。[回读结果](ui-readback.json)

截图捕获未完整包含浮层顶部，因此不以截图证明计数与布局；采用实际按钮操作、AX 状态及数据库回读交叉核对。重放合成实例可执行 `python3 docs/qa/performance-closeout-20261017/preview-fixture.py`，退出后显式合成目录保留供回读（脚本打印路径），QA 包由生命周期入口回收。

这次自定义夹具的通用冒烟有 `sourceFixtureIsolation` 和 `reopenAllClosedHidesDock` 两项失败，原始 [自定义报告](custom-fixture-smoke.json) 保留，**不算通用门禁通过**。另用不带数据覆盖的标准隔离入口重跑得到上述 46/46；不把两份报告混为同一轮成功证据。

## PR #162 同日审查与补丁

审查发现三处真实并发回归并已修复：①原版把限时读取和写入放在同一串行队列，读取超时后底层仍可能占队列，保存/删除永远无法开始；②语音密钥保存期间，新朗读立即以 `inProgress` 失败，且在途旧读取的超时可掩盖随后确认的保存；③文本主密钥已写入、备用密钥仍等待时，摘要可能用新密钥配旧服务配置发出请求。现在读取与写队列分开；旧 ACL 修复在成功读取后按当前密钥条件执行；朗读等待同服务商写入结果；文本读取等待配置事务并校验版本。回归见 `CredentialMutationTests` 的 `testTimedOutRawReadDoesNotHoldSubsequentMutationQueue`、`testSynthesisWaitsForPendingVoiceSaveAndUsesConfirmedKey`、`testTimedOutOldVoiceReadWaitsForSupersedingSave`、`testSummaryReadCannotObserveHalfAppliedKeyChange`。新测试针对上述首版行为，未把尚未运行的受控回退写成已有红灯日志。

自定义夹具两项失败分别核实：

- 以原来同类 `/tmp` 显式数据目录、无界面干预重放，[报告](custom-fixture-review-tmp.json) 只有 `sourceFixtureIsolation` 失败，`reopenAllClosedHidesDock` 通过。来源冒烟要求目录位于进程专属系统临时根下，拒绝对任意显式数据目录写入来源夹具；`/tmp` 不满足该守卫。这是该通用检查的使用边界，不是冷热未读修复失败。
- 把合成目录放在系统临时根、仍无界面干预重放，[报告](custom-fixture-review-system-temp.json) 的隔离守卫和关窗检查均通过；五项来源流程检查失败，因为预装的 2001 条历史和已有 agent 不满足通用来源冒烟的空数据前置条件。因此合成历史夹具不能当作来源通用门禁。
- 原先关窗失败在两次不干预重放均未复现；首轮同时进行了历史浮层操作，可能干扰窗口生命周期检查，但目前不能把这个推断当作已定位的产品缺陷。新包标准隔离冒烟的 [46 项报告](native-smoke-review.json) 全通过、无跳过。自定义 `/tmp` 重放另有 1 项键盘焦点跳过，原因留在原始报告。

本次补丁后全量 `swift test --skip-build` exit 0：Core XCTest 217、App XCTest 209、Swift Testing 64 + 3，共 493 项，10 项既有条件跳过、0 失败；性能门禁 exit 0，release/ad-hoc 打包 exit 0、签名校验通过。[复核摘要](review-validation.txt)。最终包二进制 SHA-256 为 `42b6be062cc8a10e8fc10518a920edb3542bb5052039611cecec7a105ec94642`；LaunchServices 注销仍报 -10814，随后查询未发现构建包及 QA 包注册残留。日常安装哈希仍为上文的 `978640e4777e1982e36f7605667f0e626b567560c832796ed950dcdf2ffe1f9c`。真实钥匙串授权、签名升级和真实来源/服务仍按原边界留后续。

## 未覆盖与边界

- 未在真实环境验证：真实旧数据迁移/升级、真实钥匙串授权允许/拒绝、保存/删除、真实服务连读和来源收件；按用户要求留到后续，不安装。
- 10 项既有 opt-in 测试依赖真实来源/音频或显式开关，按条件跳过；详见测试摘要。
- 健康面板专门的目视布局/VoiceOver朗读与“导出”按钮实点未补验；数据与 Markdown 内容由 App 测试验证。凭据等待超过 5 秒的提示未走真实 SecurityAgent；阻塞、失败、回滚和取消由原始操作替身验证。
- 未做新增大规模基准、24 小时压缩门禁或日常耗电测量。
- 日常 `~/Applications/Sonori.app` 的前后 SHA-256 均为 `978640e4777e1982e36f7605667f0e626b567560c832796ed950dcdf2ffe1f9c`，未替换；本轮两个 QA 进程退出码均 0，临时 QA 包已回收。
