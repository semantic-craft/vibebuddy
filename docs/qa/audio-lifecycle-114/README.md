# #114 音频执行生命周期

2026-10-15；开发基线 `9e8ee224`，最终提交见本目录 Git 历史。

提示音、云端正文和试听均经 AudioExecution：拥有生成后的保留、暂停/勿扰门闩、实际暂停恢复标记、代际失效、播放器及结束 continuation。原生 AVAudioPlayer delegate 和可控 adapter 都通过完成事件结束执行，不再轮询 isPlaying。PlaybackController 保留备用选择、队列、持久保存与系统语音 delegate。

## 回退测试

- `CloudPlaybackTests.testCompletionDeliveredWhilePausedDoesNotReplayOnResume`：使用旧控制器与事件 adapter 回放，2 个断言失败；新实现通过。先前已存在的恢复失败语义新增保护用例，旧实现本来通过，不冒充新修复。
- AudioExecutionTests 4 项使用可控生成/结束事件：暂停期间生成、快速解除再暂停、勿扰只阻止首次开始、自然结束回调延迟时刷新/暂停恢复不重播、取消后的迟到生成和旧回调隔离。无需计时轮询等待播放结束。
- 保留提示音、云端、双 Bot 集成测试；既有测试覆盖结束保存失败重试不重播、备用链与试听暂停。
- 最终 `swift test`：369 项，361 通过、8 跳过，0 失败（XCTest 311 项、Swift Testing 58 项）。首轮未修改的 SummaryRoutingTests.testCancelledParentDoesNotLaunchFallback 出现一次取消调度断言失败；最终复跑通过，不将波动抹去。
- `swift build`、`bash scripts/build-app.sh` 成功。打包注销报告 lsregister -10814 告警，编译/签名成功；QA 使用生命周期入口独立注销与回收。

## 实际运行

- `python3 scripts/app-lifecycle.py run --preview smoke`：隔离原生 App PID 67354，46/46 passed，无 skipped；[报告](native-smoke.json)。仅临时收件箱、内存凭据；没有安装 App。
- 本地包包含工作区原有未提交图标，仅用于隔离验证；图标及 AGENTS.md 改动不在本任务提交内。
- 音频时序由替身验证；未在真实环境验证云端音频与人耳听感，未调用真实服务或读取真实凭据。系统语音 delegate 保持原样。

## 审阅

code-review 两轴发现门闩唤醒后未重查、自然结束回调延迟时误恢复两项时序问题；均已修复并加测试。需求轴最终静态复核无新增发现。没有扩大到系统语音统一改造、来源或音色目录。
