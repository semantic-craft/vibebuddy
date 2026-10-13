# Sonori 猫耳耳机小女孩头像

SONORI-ICON-GIRL-1，tracked request `782ee38b23822e9f`。基于 PR #86 合并 `a73c08a7a40d7eb1c97c4b2c85927b5289d0e21b`。用户先看图：只交付 PR，不合并、不安装、不替换已安装 App；名称仍为 Sonori。本轮未读取真实 inbox，也没有做内存专项。

## 图像与实现

![生成的 1024 AppIcon](icon-1024.png)

以上是 **imagegen 生成的设计资产，不是 App 截图**。参考 VibeBuddy 原白猫的圆润头型和 Sonori 石板蓝底，改为白色短发、猫耳耳机、暖桃色脸颊的小女孩。没有文字、绿色、音乐符号或额外装饰。原稿与同造型黑色透明 template 位于 `Resources/Artwork/`；[完整提示与来源](prompts.md)。未修改或删除 VibeBuddy，原有 MIT 归属保留。

`swift scripts/generate-app-icon.swift` 只做缩放打包，输出 16/32/128/256/512 pt 各 1x/2x 的完整十张 PNG，1024 主图，以及 17/34 px 菜单头像。`iconutil -c icns Resources/AppIcon.iconset -o Resources/AppIcon.icns` 生成 macOS 图标。

旧 CatGlyph 绘制由 AvatarGlyph 读取图像替换；SwiftPM 资源随发行 App 一起打包。菜单栏仍是 17pt template，系统根据实际菜单栏选择前景。状态优先级、橙/蓝/紫状态点与未读数逻辑完全不变。

## 原生菜单栏证据与边界

| 系统 Light，PID 94707 | 系统 Dark，PID 95717 |
|---|---|
| ![Light 下原生状态栏视图](menubar-light.png) | ![Dark 下原生状态栏视图](menubar-dark.png) |

两张都是运行中的 **Sonori 自身 NSStatusBarWindow.contentView 原生视图快照（106×66 px）**，不是整条菜单栏或桌面截图，也不是把生成图换底色。只包含隔离 fixture 的头像与未读数。保存后已重新打开检查，没有控件缺失。

先尝试 App 内浅深外观，发现两张像素相同，因此又核对系统设置：原值 Light，临时切换到 Dark，用新的隔离进程取图，随后明确恢复 Light。系统 Light/Dark 的两张最终文件仍具有同一 SHA-256：`3de07e5841b4b6b07ad6da35c350165a684a39fd65c926ce3015c9c4745d61d1`。这是当前菜单栏在两种系统外观下都采用白色前景的实际结果；**未证明黑色前景/浅色菜单栏背景组合的视觉效果**。没有改壁纸、菜单栏配置或人为给快照补背景。

复放：`open -n dist/Sonori.app --args --ui-smoke-test --lineup-preview --menu-bar-capture`。先等待该 PID 的烟测 JSON，再在捕获窗口内切换外观并恢复。原生图位于系统临时目录 `sonori-menu-<PID>-light.png` / `dark.png`。

## 验证

- `swift test`：289 项，281 通过、8 项真实来源/可听音频 opt-in 跳过、0 失败。
- 补充 `swift test --filter MenuBarShellTests`：9/9，通过菜单 template 两档尺寸、透明负空间/实体轮廓及原状态优先级断言。
- `bash scripts/check-design.sh`、`bash scripts/build-app.sh`、`codesign --verify --deep --strict dist/Sonori.app` 通过。首次打包注册清理出现 -10814 告警，编译与签名成功；退出隔离进程后清理重试通过。
- 两轮 UI smoke **48/48、0 跳过**：[Light](smoke-94707.json)、[Dark](smoke-95717.json)。fixture-only，未改或放宽烟测。
- 十张 iconset 尺寸逐张核对；主图 1024×1024；可见像素中绿色主导（G 比 R/B 均高 0.04）为 0。template 原稿 609257 个实体像素、963259 个透明像素，非黑实体像素为 0；保留 alpha。
- 详见 [命令摘要](test-results.txt)。系统 Light 已恢复，两隔离进程已退出，未更换安装包。

未验证：用户对造型的最终接受、其他 macOS/显示缩放、真正浅色菜单栏背景下的黑色前景、各状态点的逐态视觉。本轮只验证头像资源及既有逻辑回归，不把测试当作这些体验验收。
