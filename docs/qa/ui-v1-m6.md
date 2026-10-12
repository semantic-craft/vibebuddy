# M6 两档提示与摘要：实现与验收记录

2026-10-12。**收尾复验：工程门槛通过，提交功能分支供 PR 审阅，不合并。** 真实模型摘要质量与用户试听尚未完成，#7 保持开放，不使用自动关票关键字。

## 当前收尾结果

交付：[PR #21](https://github.com/semantic-craft/sonori/pull/21)，实现提交 `1e24360`；后续仅同步 PR 链接，不改受验产品源码。

- 原 M6 会话已明确停止操作，入口会话已收到不重复派发通知；在原工作区、原分支接续。
- 当前宿主 `git fetch origin` 成功；`swift build`、`swift test`、`bash scripts/build-app.sh` 均 exit 0，无需 `--disable-sandbox`。旧 AppKit、音频与 LaunchServices 失败没有复现，不改断言、不增加跳过、不为环境问题修改产品实现。
- XCTest：Core 56 项（3 跳过），App 67 项（5 跳过），共 123 项（8 项原有 opt-in 跳过）、0 失败；Swift Testing 46 项全部通过。见 [测试](m6-evidence/closeout-tests.log)、[构建](m6-evidence/closeout-build.log)、[打包](m6-evidence/closeout-package.log)。
- `open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview` 成功；本次 PID **55536**，**47/47** 原生检查通过。严格核对 JSON 的 PID，未采用旧 PID 73351 的 42 项结果。见 [本次 JSON](m6-evidence/closeout-smoke.json)。音色侧栏初始化较慢，约一分钟内完成；未作为性能优化范围。
- Computer Use 使用当前打包完整路径检查：⌘, 打开设置，点击摘要后出现独立页；七家服务商及自定义兼容服务选项齐全；⌘L 打开阵容，分段工具栏、来源副标题、同部门不同提示音与规则入口可见；点击＋出现部门输入，空名称时添加禁用。截图与 AX 树在本次收尾会话中；实际 VoiceOver 朗读、菜单栏鼠标展开及用户听感未据此宣称通过。隔离实例已退出。
- 本轮最初按应用名连接误启动旧版本，随即退出，未操作其内容；后续仅验证上述独立产物。
- 本次产品源码与上轮工作文件一致；[本次源码哈希](m6-evidence/closeout-source-sha256.txt)、[本次产物哈希](m6-evidence/closeout-artifact-sha256.txt)定位受验版本。基于 `origin/main b89a508` 整理，仅上游文档变化，不需要重复构建。
- 原始失败证据保留在下方“历史”部分，不能视为当前阻塞。真实服务、私人来源及人耳听感未运行；此 PR 不安装、不合并，不进入 SON-09/10。


## 历史：首轮工作源与阻塞

- 唯一工作目录：`.worktrees/m6-cues-summary`，分支 `codex/ui-v1-m6-cues-summary`，本地 HEAD `2e80375969324bce44121f7272dd183304152a7e`。本轮修改在工作文件中，不能把 HEAD 当作已包含 M6 的提交。
- 远端 main 已核对为 `b89a50880eccbe131f5327d5186781a7ddec8774`，新增 #20 仅更新 STATUS、DECISIONS、M5 QA；工作文件已保留这三份上游文档。尚未 fetch/rebase。受验代码文件哈希见 [source-sha256](m6-evidence/source-sha256.txt)。
- 当前权限将工作区 `.git` 标为只读。`git fetch origin` 返回 `cannot open '.git/FETCH_HEAD': Operation not permitted`，没有尝试绕过限制写入或另建仓库。尚无远端同名分支或 PR。
- [issue #7 交接记录](https://github.com/semantic-craft/sonori/issues/7#issuecomment-6119049735)。恢复 Git 写入和正常图形会话后，在同一工作区继续；不新建重复实现聊天。

## 历史：首轮对照验收

| 项目 | 本轮结果 | 证据与边界 |
|---|---|---|
| 普通完成只响提示音 | fixture/stub 通过 | cue 在系统音色校验与模型处理之前分流；无可用声音也不调用语音或摘要；暂停、继续、跳过通过 |
| ★ / [里程碑] / milestone 与自定义关键词 | 通过 | 不区分大小写、忽略空关键词；每次全文朗读优先于摘要；已有 cloud stub 核对发送完整正文 |
| 10 种内置短音与部门错开 | 通过解码与分配测试 | 原创本地 PCM，0.36–0.68 秒，10 个不同 WAV 均由 AVAudioPlayer 解码；同部门前 10 位不重复，超过 10 位循环。没有宣称人耳已听 |
| 首条用户消息上下文 | fixture/stub 通过 | Codex、Cursor、Antigravity、Grok Bot 显式用户记录取首条，Swift Character 上限 2000；实际 URLProtocol 请求体核对；后续用户消息不发送 |
| 摘要失败回退原文并注明 | 通过 | 原语言摘要失败写 textFailure，保留原文，清空旧 summary/processed；翻译失败仍停止，避免目标音色读错原文 |
| 队列快照与旧数据 | 通过 | 入队固定档位、音效、语言、需求、模型；重启保留。旧队列没有 tier 时保留全文路径；旧 profile 首次加载分配提示音 |
| 独立摘要页 | 已实现，原生待验收 | 七家服务商与自定义兼容地址、推荐模型菜单及手填、默认朗读方案/语言。通用页旧弹窗已移除；bot 独立偏好显式覆盖默认值 |
| P2-8 阵容 | 已实现，原生待验收 | 工具栏 segmented、＋弹出输入、来源副标题、内部 ID 悬停、正在播报条、220–340 列宽、两档标记 |
| P2-9 菜单栏 | 已实现，原生待验收 | SF Symbol 播放控件及标签、时间与档位、底部入口/快捷键、退出收进更多菜单、标题层级调整 |
| swift build / swift test | 编译通过；全量测试未通过 | 见下表，不能勾选 #7 的完整 build/test 门槛 |
| 真实模型摘要质量、人耳试听 | 待真机 | 本轮不读取或调用真实 Key、钥匙串及私人来源 |

上下文以当前选定来源的可读记录为边界：缓存缺失或不含用户消息时不补猜；无法证明已淘汰的记录就是会话起点。Yobiru 是独立回执，没有可靠会话首条消息，因此不从其他回执拼接需求。四来源真实格式与真实质量仍待独立验收；fixture 不代表私人来源已验证。

## 历史：首轮执行证据

全部在非 login shell、当前外层沙箱内运行，未加载开发凭据。

| 命令/检查 | 结果 |
|---|---|
| `swift build` | SwiftPM 创建嵌套 sandbox 失败：`sandbox-exec: sandbox_apply: Operation not permitted` |
| `swift build --disable-sandbox` | exit 0；仅关闭 SwiftPM 自身的嵌套沙箱，外层权限保持。[日志](m6-evidence/build.log) |
| 定向测试（下方命令） | 65 项，3 项显式真机跳过，0 失败。[日志](m6-evidence/focused-tests.log) |
| `swift test --disable-sandbox` | exit 1。Core 56 项、3 跳过、0 失败；Audio 43 项及韩语 2 项通过。AppKit 胶囊/激活策略 3 个用例共 9 个断言失败（activationPolicy 为 -1）；App 测试未输出完整结束汇总。UI 真音频用例 4 个断言失败，状态为 `Your Mac could not play the audio.`。[原始日志](m6-evidence/full-tests.log) |
| `bash scripts/build-app.sh --disable-sandbox` | exit 0，release 编译、ad-hoc 签名、严格签名校验通过。[日志](m6-evidence/package.log)、[产物哈希](m6-evidence/artifact-sha256.txt) |
| `open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview` | LaunchServices `-10827 kLSNoExecutableErr`；已核对可执行文件存在、有执行权限、为 arm64 Mach-O 且签名校验通过，原因尚未在正常图形宿主排除 |
| 同参数直接启动打包可执行文件 | PID 87795，SIGABRT（shell 134 / subprocess -6），没有新 smoke JSON。[结果](m6-evidence/native-result.json) |
| 差异检查 | `git diff --check` 通过 |

```sh
swift test --disable-sandbox --filter 'ProgressCue|ReportText|CodexSource|CursorSource|AntigravitySource|BotCacheSource|ReadingPlayback|CloudPlayback|Lineup'
```

全量记录保留宿主失败，没有删除、跳过或放宽这些测试。最后一次定向测试增加了完整回报请求体断言；全量测试后仅调整编辑器缩进、菜单栏提示音说明和冒烟控件标识；最终代码另外完成编译与打包。没有本轮原生 JSON，不引用 M5 的 42/42 充当本轮结果。M6 冒烟已接入原有流程，新增摘要面板、服务商控件、阵容工具栏及托管菜单栏视图的控件存在性检查；仍需运行验证，不代表实际菜单栏点击或 VoiceOver 操作已验收。

## 取舍与来源

- UX：普通完成减少打断；历史手动重播始终进入朗读路径。默认读原文；bot 的独立偏好明确显示，避免设置看似可用却被默认值覆盖。翻译失败不擅自换语言。
- DX：使用现有持久队列、ReportTextService 和音频播放器；没有新依赖。原创音效不依赖系统声音安装。分级基于枚举与规则，不解析界面文案。
- AX（agent 上下文）：状态、限制和版本证据集中本文件；无障碍层面补充图标标签与控件标识，但实际读屏、键盘和视觉仍待正常宿主。
- 推荐模型表改编自 VibeBuddy MIT `CompletionSummaryConfiguration.swift`，只读取源码，不读取其配置或凭据；源文件 SHA256 记录于 [port-manifest](../port-manifest.json)。推荐值可手填，未做真实模型可用性/质量验收。
- Gemini 使用官方 [OpenAI compatibility](https://ai.google.dev/gemini-api/docs/openai) 的 Chat Completions 地址；Grok 参考 [4.7 开发指南](https://docs.x.ai/developers/grok-4-7)；豆包地址参考 [Base URL 及鉴权](https://docs.volcengine.com/docs/ark/base-url-and-authentication?lang=en)。查阅于 2026-10-12。
- Apple HIG 链接 [Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars)、[Accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility) 本轮抓取只返回 JavaScript 提示；界面按仓库规格和已提供审查材料落实，未声称完成新一轮视觉 HIG 审查。

## 历史：首轮接续次序

1. 在允许 `.git` 写入且有正常 WindowServer/音频访问的同一工作区 fetch，确认 main，再按实际差异 rebase；保留本轮代码与 #20 文档更新。
2. 运行标准 build/test/打包；用双隔离参数启动，核对本次 PID 和完整 smoke checks，修复实际失败，并退出该隔离进程。
3. 检查 P2-8/P2-9 的真实布局、鼠标、键盘和无障碍；摘要质量及人耳试听继续明确待真机。
4. 门槛满足后更新本记录、STATUS 和 PR 草稿，提交推送原分支并开一个 `M6：` PR；届时才使用 `Closes #7`。本轮没有达到该门槛；不合并。
