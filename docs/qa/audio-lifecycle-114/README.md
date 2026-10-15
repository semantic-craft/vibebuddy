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

## PR #120 合并前复审（2026-10-15）

- 固定审阅基线 `c8d20068`，实现头 `af5f9d22`；独立检出 `.worktrees/review-pr120`，没有主工作区未提交图标和指令修改。
- 规范轴：无新增硬违规或阻断问题。需求轴：没有可证实的真实路径缺陷。上轮门闩/迟到回调/暂停恢复修复保持有效；本次未修改生产代码。
- 回退测试：新增 `testCancelWhileWaitingForResumeReleasesClipAndAllowsNextPlayback`，验证生成完毕后在暂停门闩中取消能够释放执行并播放下一项。它在既有实现直接通过，是补覆盖，不冒充先失败后修复。AudioExecutionTests 5/5。
- 真实使用情况：显式 `SONORI_NATIVE_AUDIO_ACCEPTANCE=1 swift test --filter ProgressCuePlaybackTests.testNativeAudioPlayerDeliversCompletionForSilentCue`，真实 AVAudioPlayer 播放本地 bell WAV、音量为零，成功收到完成 delegate，1/1。默认测试不要求音频输出设备，保留显式 opt-in。不是云端或人耳验收。
- 最终全量 `swift test`：371 项，362 通过、9 跳过、0 失败；新增原生音频项在默认套件跳过，已按上一项单独通过。`swift build` 和 release 打包通过。打包依然报告注册注销 -10814 告警，构建与验签成功。
- 本轮隔离原生 App PID 92841：46/46 passed，无 skipped；[新报告](review-native-smoke.json)。使用生命周期入口退出并回收临时包，无安装行为。
- 没跑到的项目：原有8项 opt-in 检查未启用；云端服务、真实凭据/来源、人耳听感未验证。本轮没有重复触发此前摘要取消测试的波动。
- 用户本轮明确授权验证后 squash 合并 #120，覆盖先前本 PR 的不自合并约束；仍不安装，不改生产配置或数据。

合并前主线新增 #119（`3d3d0f1`），已同步图标及双方追加文档；冲突仅 HANDOFF/DECISIONS，生产 Sources/Tests 与上述本轮验证版本一致（仅测试新增已覆盖）。资源修改由 #119 自身验收，本轮不重装。
