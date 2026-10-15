# 摘要保真提示回归（2026-10-15）

基线为源工作区本地 `origin/main`：`0cf5b44a9b26966b0c4b29fb1d4f9dd50c2d4d12`。
独立 clone：`.worktrees/e2e-summary-faithfulness-20261015`；
分支：`codex/e2e-summary-faithfulness-20261015`。未向远端刷新或推送。
来源为主验收流程捕获的真实 Gemini 反例；本任务仅本地提交，供 cherry-pick，不安装、不合并。

## 判断与原始反例

输入：

> [里程碑] SONORI-GROK-E2E-CODEX-PLAY：这是一条真实音色测试回报，验证接收和播放，不代表人工听感已经通过。

主验收记录的 Gemini 输出：

> 已完成 SONORI-GROK-E2E-CODEX-PLAY 真实音色测试，成功验证了音频的接收与播放功能。需要说明的是，当前结果仅验证了技术接收与播放，并不代表人工听感已经通过。

输入描述用途，未提供接收／播放成功的结果；输出的“成功验证”缺乏依据，
“已完成”也增强了原文的完成程度。保留人工听感限制不能为技术成功提供依据。
这不等于判定所有摘要或实际播放失败。主验收流程另行报告 Grok Bot 中文 → Gemini
日语摘要 → Grok Ara ja-JP 正文已 played，且保留未验收语义；此处仅记录主验收补充，
未读取该轮记录或把它当作本补丁的新验收。

旧提示已有 finalText 唯一事实来源、不得编造与保留未验证范围等要求，
但同时要求“首句说明重要结果”，未明确只有测试用途、没有结果时应如何表达。
现有 decode 守卫检查响应结构、结束原因、工具调用、长度、Markdown 与语言；
没有源文事实对齐结构，不能证明摘要语义保真。

## 最终修复范围

- 通用与日语提示明确：没有结果时只说明用途；标签、任务名与上下文不是成功证据；
  保留一项未验收限制不允许新增另一项成功结论。
- 内存生成缓存版本从 `report-editor-v2` 改为 `report-editor-v3`。
- 不添加关键词／正则输出拒收，不增加模型请求，不改变供应商备用、播放或数据结构。
  历史已保存摘要、已准备播放文本不迁移、不重写。
- 新增请求契约回归，覆盖 Gemini／Qwen、原语言／中文／日语及三种表达风格，
  核对实际发出的提示与 finalText / taskContext / expressionPreference 分离。
  真实反例作为格式解码样本保留，明确它仍可通过格式检查。

## 验证与限制

在非 login shell、无真实服务凭据下执行：

- 将本 clone 的提示文件暂换为基线版本，保留新测试，运行
  `swift test --filter SummaryFaithfulnessTests`：两个请求契约用例失败，共 30 个断言；
  真实反例的格式解码用例通过。随后恢复本补丁提示，无其他工作目录写入。
- 最终 `swift test`：381 项，371 通过、10 跳过、0 失败；新增 3 项全部通过。
  XCTest 为 Core 174 项（4 跳过）、App 149 项（6 跳过），Swift Testing 为 58 项通过。
  跳过项均为显式 opt-in 的真实来源／原生音频验收，不计通过。
- `swift build` 通过；`bash scripts/build-app.sh` 的 release 编译、ad-hoc 签名及
  `codesign --verify --strict` 通过，产物只在本 clone 的 `dist/Sonori.app`。
  注册收尾 `lsregister -u` 返回 `-10814`，脚本报告 cleanup incomplete 警告后退出 0；
  不将这一结果记为入口清理通过，未为此启动或安装 App。
- `git diff --check` 和改动文档的本地链接目标检查通过。
- 中间方案第一次全量运行曾在未修改的
  `SummaryRoutingTests.testCancelledParentDoesNotLaunchFallback` 断言 `calls.isEmpty`
  失败一次；该测试单独复跑和后续全量均通过。测试先创建 Task 再 cancel，
  空调用断言存在调度时序依赖；本补丁未修改该测试或取消逻辑，不隐去首次失败。

上述红绿证明新增提示契约在实际请求构造中的生效，不是模型输出的红绿验证。
用于复验最终补丁的命令：

```sh
swift test --filter SummaryFaithfulnessTests
swift test
swift build
bash scripts/build-app.sh
```

离线回归可以证明提示契约改变及格式守卫的边界，不能证明 Gemini 实际生成已不再
出现该错误。未读取真实凭据，未发真实模型请求，未运行 App、安装或人工听音。
线上质量复验需在后续获授权的真实调用中，对同一输入逐项检查是否新增完成／成功断言；
不能仅以正文 played 判定语义保真。
