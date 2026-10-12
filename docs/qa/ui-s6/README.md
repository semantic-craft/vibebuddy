# S6 阵容列表与检查器

本次只在 `codex/ui-s6-20261012` 的独立 clone 交付，无真实来源／凭据访问、无安装、无合并。

## 改动与边界

- 原生 NavigationSplitView 平台侧栏、List 和 .inspector；状态符号加文字，ⓘ 打开对应来源详情。
- 名称、声音搜索与试听、三档规则／关键词、朗读方式、备用声音和原始身份集中在 Form(.grouped)。改变声音／规则／朗读设置沿用 S4 的整体覆盖语义；恢复跟随恢复整套平台默认。
- 「我的分组」仅映射用户显式创建的 lineupDepartments，空库不显示该段；旧名册部门不自动变为用户分组。拖拽与右键均只修改既有 department。预设包是用户主动执行的批量声音覆盖，不是分组分配规则。
- Cursor 依已有工作区折叠且不跨账号；Codex/Antigravity 尚无项目字段，保留独立行，不读取来源或猜测路径。展开后每个会话仍为独立稳定身份。
- 「已结束」筛选提供明确空态；本片不引入 S7 的生命周期分类、7 天自动隐藏或 30 天清理。
- 钉住存入 ShellPreferences 的 `lineupPinnedSpeakers`，键为完整身份的稳定 JSON token；隔离模式使用进程专属 suite。当前置顶，S7 清理实现需读取此状态。

## 工程验证

- `swift build`：通过。
- `swift test`：148 项 XCTest（8 项既有隔离／环境检查跳过），45 项 Swift Testing 通过，0 失败。
- `bash scripts/build-app.sh`：通过，ad-hoc 签名产物仅在本工作区 dist。
- 三项新逻辑回归：工作区折叠不串账号、不误合并无项目会话；显式分组映射及移动不改变声音；钉住完整身份持久化。
- 首轮测试发现 JSONEncoder 默认键序不稳定，折叠键未必相同；已改 sortedKeys，复跑通过。旧 token 的解码不变，收件箱格式不变。

## 隔离界面

仅运行 `open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview`。所有截图为 fixture，不代表真实接入、云服务试听、人耳听感或 VoiceOver 验收。首轮原生检查 46/47 通过：旧 M6 子检查仍查找已删除的部门按钮。仅将该项改为新菜单的 `lineup-actions` 标识，未放宽其他断言。


最终 PID **47549**：原生检查 **47/47 passed，0 failed，0 skipped**，见 [smoke.json](smoke.json)。最终工程日志：[构建](build.log)、[测试](test.log)、[打包](package.log)。

实际界面操作已确认：会话折叠／展开、选择行打开检查器、新建分组、右键添加成员及分组筛选、钉住后列表置顶、ⓘ 打开 Grok Bot 对应来源详情。检查器可滚动到高级项。拖拽路径由相同原子 moveAgents 操作支持，本轮未做鼠标拖动验收；VoiceOver、深色模式及人耳试听仍待用户验收。

![平台侧栏、会话展开与声音检查器](lineup.png)

![朗读、高级设置与钉住后的置顶结果](inspector.png)


## PR #39 复核修订：尺寸规则与 main 合并

本轮通过 `git fetch origin`、`git merge origin/main` 合入 `4b71e26`，没有 rebase。HANDOFF 保留 main 的 S1–S5 已合并进度和尺寸要求，补回 S6 PR；DECISIONS 保留 main 全部表格条目并追加本轮说明。最终文件没有冲突标记。

S6 的 LineupWall（含预设包）、LineupVoiceDrawer 全部禁用 caption/caption2/footnote；正文、状态、说明为 body，只有时间戳为 subheadline。控件显式 regular，图标按钮标签内定义 28×28 最小点击区和矩形命中范围，已有无障碍名称保留。平台徽标改为 16pt。列表最小行高 32pt，卡片外显式保留 4pt 行间距（macOS 不支持 listRowSpacing），间距与 padding 使用 4/8/12/16/20。行表面采用 8pt 圆角、1pt 语义边框，悬停加深；0.15s easeInOut，读取 accessibilityReduceMotion 后关闭。增强对比度时使用更深边框。

未新增仅断言外观实现的测试。静态扫描确认禁用字号／小控件无命中，并逐行核对 main 决策保留。最终构建、测试、隔离结果记录如下；旧截图和 PID 47549 为首版证据，不作为本轮验证。

- 最终 `swift build`、`swift test`、打包通过；148 项 XCTest（8 项既有跳过），45 项 Swift Testing，0 失败。日志：[构建](revision-build.log)、[测试](revision-test.log)、[打包](revision-package.log)。
- 最终隔离 PID **69547**：47/47 passed、0 failed、0 skipped，见 [本轮冒烟](revision-smoke.json)。已实看展开会话与检查器、音色选择列表，文字及点击区域放大后仍可滚动访问；未切换系统减弱动态效果，关闭动效的环境分支经代码检查。

![修订后阵容和检查器](revision-lineup.png)

![修订后音色列表](revision-voices.png)

推送时 main 又合入 #34/#40，本轮继续以 merge 合入 `e2723e0`，保留新的 Grok 功能与 S5.5 规划。S5.5 的 Theme/AXID 尚未在 main 提供，本轮按用户明确的尺寸／token 修复范围交付，不代做该切片；后续接入统一 Theme 时替换 S6 局部样式。合并后的 build/test 另行复跑，前述 PID 69547 截图／冒烟是在合入 #34/#40 前的本轮 UI 版本。

合入 `e2723e0` 后的最终 `swift build` 与 `swift test` 均通过、0 失败，见 [最终构建](final-build.log)／[最终测试](final-test.log)；main 决策表格逐行保留检查及冲突标记扫描通过。
