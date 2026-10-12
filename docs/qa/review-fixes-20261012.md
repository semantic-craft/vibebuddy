# 审阅修复验收（2026-10-12）

对应 [完整审阅](../reviews/grok-build-full-review-20261012.md)。本记录保存验证证据；进度只在 [HANDOFF](../HANDOFF.md) 维护。

## 修复与回归

- P1-1：修改地址/模型沿用凭据 ID，留空保留 Key；换服务商须新 Key，覆盖旧凭据并撤销旧队列文本服务；关闭删除当前及队列已知的 Sonori 摘要凭据。内存凭据测试覆盖保留、替换、删除。
- P1-2：无效 JSON/不完整完成事件按条跳过，两条有效记录仍返回；身份变化仍拒绝整批。短暂解析失败保留 Codex 基线；来源文件消失、身份变化、离线或重启仍静默恢复。沿用现有测试辅助方法，无新增 fixture。
- P1-3：结果写盘失败也释放当前播放、合成和准备状态，保留未保存结果。磁盘恢复后的 pump 先保存结果再播下一条；用户可暂停/继续触发重试，无需重启。回归通过把临时 inbox 文件换成目录制造真实写入失败。
- P1-4 / #16：焦点/快捷键前记录前台 PID 与 keyWindow；环境不满足或投递事件未被观察到且未产生结果时为 skipped，附原因。有事件但行为未变化仍 failed；等待有 10 秒上限。结果文件按 PID 独立。
- P1-5：Edge 行有一行发送说明；统一语音发送入口首次弹确认，覆盖测试、试听、回报、备用声音。取消不发请求，确认记入偏好；内存注入测试验证取消零请求、允许后复用确认。
- P1-6：胶囊只显示昵称、音色与单行标题，有关闭按钮、保留不抢焦点；去掉全 Space 与全屏辅助层。原胶囊回归增加鼠标和 Space 配置约束。
- P2 清理：删除未使用 SonoriUI/对应测试、VoiceStyle/persona 路径、manga/SVG；保留音色目录与历史移植许可记录。HTTP 402 映射已有额度错误并扩展现有 wire 测试；校正过期 spec/smoke 说明。未扩展存储架构或测试基础设施。

修改前实际运行两条新回归：Codex 遇坏 JSON 抛错；播放写盘失败后 current 未释放、下一条超时。修改后同路径通过。

## 工程验证

在指定工作区、非 login shell 中执行，未加载开发凭据：

| 命令 | 结果 |
|---|---|
| `swift build` | 通过 |
| `swift test` | 134 XCTest（8 个既有 opt-in 跳过），45 Swift Testing；0 失败 |
| `bash scripts/build-app.sh` | release arm64、ad-hoc 签名通过，仅生成当前 `dist/Sonori.app` |

删除旧 SonoriUI 后 Swift Testing 少 1 项；新增 5 个真实缺陷回归，无新增框架、harness 或 fixture。8 项跳过仍是来源/听音等真实环境检查，不能算用户验收。

## 当前冒烟重放方式

```sh
open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview
```

等待本次系统临时目录 `sonori-m1-smoke-<PID>.json` 生成（焦点受限时可需约 90 秒）。核对进程路径、两项隔离参数、JSON 的 `processID` 和时间；读取 `checks` 的 `passed`、`failed`、`skipped`，并查看 `skipReasons` 与 `observations`。skipped 不算通过；有 failed 应排查产品行为，不能改写为环境跳过。旧固定文件与布尔 JSON 仅为历史证据。

实际运行结果与二进制哈希见下方；隔离实例不读真实来源或钥匙串，不安装、不改变登录项。

- 后台启动请求 `open -n -g`，PID 12568：46 passed、0 failed、1 skipped（搜索时未获前台/keyWindow），[JSON](review-fixes-background-smoke.json)。胶囊焦点与暂停快捷键实际通过。
- 冒烟二进制 SHA-256：`5224e2ebdf88abda49052a926e0ed2c640c416259e10a7ea725d258523a0802f`。
- 正常启动请求 `open -n`，PID 17040：46 passed、0 failed、1 skipped（搜索时未获前台/keyWindow），[JSON](review-fixes-foreground-smoke.json)。两次启动均出现系统切换前台，不宣称整轮持续处于前台。
- 两个隔离进程均已结束。未调用真实服务、未验证人耳听感；Edge 原生弹窗点击、胶囊关闭与切换 Space 的用户体验仍由 #9 真机检查覆盖。
