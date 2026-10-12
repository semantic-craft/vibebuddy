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
