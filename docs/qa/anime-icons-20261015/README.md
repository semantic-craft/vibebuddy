# 三端图标接入（2026-10-15）

用户选定 Mac/Dock B、菜单栏 C、手机版 A，并明确要求验证后更新安装。原稿在 `Resources/Artwork/Anime-20261015/`；Mac 打包器分别读取 B 和 C，手机资源进入 sonori-ios 的 AppIcon asset catalog。状态点、播放和配置含义不变。

## 本轮验证

- 回退测试：这是用户选定资源的替换，没有行为缺陷对应的先失败回归；检查源图、输出尺寸、打包资源和实际安装身份。先前 Gemini CLI 拒绝回归来自 #110，本次全量测试继续通过。
- `swift build`、`swift test`、`bash scripts/build-app.sh` 成功。XCTest Core 158 项（3 跳过）、App 134 项（5 跳过），均零失败；Swift Testing Audio 55 项、App 3 项通过，共 342 通过、8 跳过。
- 独立 QA PID 19678，UUID domain 绑定，[原生报告](smoke.json) 48/48 通过；实际打开隔离阵容，Gemini CLI 平台入口不存在。退出后本轮 QA 包/目录已回收。
- C 源图 alpha 同时包含透明和不透明像素，打包成 17/34 像素 template；[白底多尺寸预览](menu-size-preview.png) 检查了长发/耳机轮廓。它是资源渲染预览，不是真实菜单栏截图。
- 安装到既有 `~/Applications/Sonori.app`，版本 0.4.1 (5)，沿用原 Apple Development 签名身份并验签，生命周期入口生成 ZIP 备份；没有改配置和历史数据。
- 安装 ICNS 与仓库 SHA-256 一致，系统 NSWorkspace 实际返回 [B 图标](macos-system-icon.png)，不再是用户截图里的赛博头像。正式进程重新运行。
- 构建收尾旧脚本返回 -10814（未注册）警告；安装采用生命周期入口，完成注册及收尾。

## 边界

Dock 的 CUA 读取超时，未取得 Dock 和真实菜单栏浅深色截图；不把系统图标服务返回值或离屏模板渲染称为 Dock 像素验收。未触发真实模型/音频。手机版真机安装和主屏幕证据见 sonori-ios 对应 QA。PR 不自合并；本次安装由用户直接授权。
