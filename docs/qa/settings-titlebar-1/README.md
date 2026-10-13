# 设置标题栏衔接修复

范围：SONORI-SETTINGS-TITLEBAR-1，tracked request `42ee3fbab99bd298`。基于 PR #85 已合并的 `0d89da0660046db331b64fc97c99ab12bc41d692`，只改四个设置页共用窗口装饰。没有改状态采集、业务逻辑、AGENTS 或已安装 App。

## 复现与判别

基线隔离实例 PID 80803，先等烟测完成（48/48），再用 CUA 打开设置 → 状态，保存 [修复前真实窗口](before-light.png)。右侧标题栏底部有一条横线，在侧边栏边缘终止；侧边栏背景已延伸到窗口顶部，标题与红绿灯已在同一水平行。因而不需要重建 NavigationSplitView 或自定义标题栏。

复放命令：`open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview`。烟测写完后再进行人工/自动化点击，避免干扰其焦点检查。现有烟测不能判断这条接缝，视觉验收以真实窗口截图为准，不新增只复述属性值的单元测试。

## 修复

设置窗口已有 `.unified` 工具栏，系统 `.automatic` 标题栏分隔线仍只出现在 detail 列。共用 `SettingsWindowView.configure()` 使用 `.fullSizeContentView` 与透明标题栏背景，让原生 split view 延伸到统一标题栏下，并以 `.none` 去掉 detail 独有的横线。保留原生侧边栏、红绿灯、标题与安全区，不设置自定义按钮坐标、不添加补偿 padding。该设置作用于通用、平台、声音与摘要、状态四页，并在窗口重新成为 key 时维持一致。

第一轮只去除横线（PID 84293，烟测 48/48）后仍看到标题栏独立底板造成的小台阶，因此补齐全尺寸内容与透明背景，第一轮结果亦保留。

接口依据：[Apple fullSizeContentView](https://developer.apple.com/documentation/appkit/nswindow/stylemask-swift.struct/fullsizecontentview)、[titlebarAppearsTransparent](https://developer.apple.com/documentation/appkit/nswindow/titlebarappearstransparent) 和 [Apple NSWindow.titlebarSeparatorStyle](https://developer.apple.com/documentation/appkit/nswindow/titlebarseparatorstyle) 定义其控制标题栏与内容间分隔线，窗口级设置覆盖 split item 的偏好。

## 当前验收

在本机 macOS 27.0.1，最终隔离 PID **86010**：

- `swift test`：289 项，281 通过、8 项 opt-in 真实来源/可听音频跳过、0 失败，见 [测试摘要](test-results.txt)。
- `bash scripts/build-app.sh`：通过；`codesign --verify --deep --strict dist/Sonori.app`：通过；`bash scripts/check-design.sh`：通过。
- 隔离 UI smoke：**48/48 通过，0 跳过**，见 [原始结果](sonori-m1-smoke-86010.json)。烟测完成后才点击窗口；未放宽或删除任何检查。
- CUA 实际切换四页：[通用](general-light.png)、[平台](platforms-light.png)、[声音与摘要](voices-light.png)、[状态浅色](titlebar-light.png)。红绿灯、侧边栏开关和页面标题同一行；侧边栏分界连续到顶部，无独立标题栏底板小台阶。保留内容正常滚动，超出可见范围的表单仍在滚动区域内。
- [状态深色](titlebar-dark.png) 由隔离 App 内外观开关切换。两张交付截图保存后重新打开检查，文字、按钮与原生窗口装饰完整；不是视图缓存或生成图。
- 基线、第一轮和最终隔离进程均已退出，生成 App 的 LaunchServices 注册清理成功。未替换已安装应用。

![浅色](titlebar-light.png)

![深色](titlebar-dark.png)

## 边界

全部界面操作为隔离 fixture；声音服务使用内存凭据，来源监听关闭。浅深色仅调整隔离 App 的外观，不改系统设置。未验证其他 macOS 版本、辅助功能显示缩放或真实来源/声音服务；这些不计为通过。先前状态面板验收的焦点失败保留在 `../status-panel-1/smoke-77980.json`，没有覆盖或删除。
