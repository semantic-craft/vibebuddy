# VibeBuddy 架构

VibeBuddy（Rust 内核 crate 沿用 `sonori-*` 命名）使用 Rust 内核、版本化 C ABI 与 macOS 原生 AppKit／SwiftUI 宿主（并配有 iOS 伴随客户端）。当前产品行为见 [DECISIONS](DECISIONS.md)，界面约束见 [DESIGN-SPEC](DESIGN-SPEC.md)。

## 状态与模块所有权

| 模块 | 职责 |
|---|---|
| `sonori-contract` | 跨模块类型、意图和不变量；不依赖其他工作区 crate |
| `sonori-domain` | 纯内存收件箱、设置、声音继承与播报规则；不做 I/O |
| `sonori-ingest` | 四个受支持平台的解码、Hook 安装、本机 HTTP 接收与文件来源读取 |
| `sonori-audio` | 语音供应商协议、摘要管道、PCM 播放队列 |
| `sonori-macos-sys` | Security、NaturalLanguage、语音与系统能力桥 |
| `sonori-app` | 启动、设置加载、常驻运行时、CLI 与隔离验收 |
| `sonori-host-api` | C ABI 生命周期、快照投影与用户意图派发 |
| `platforms/macos` | AppKit 菜单栏／窗口／胶囊／Dock 与 SwiftUI 内容 |
| `platforms/ios` | iOS CloudKit 播报收听伴随客户端 |

Rust 拥有业务状态。宿主通过 `SonoriBridge` 初次获取完整快照，后续由 `sonori_runtime_wakeup_fd` 驱动事件唤醒与零空转轮询，按 revision 读取增量 `WorkbenchSurfacePatch`，后台由 `PathProber` 异步探测工作区路径与有效性，通过类型化意图修改状态。ABI 头文件在 `crates/sonori-host-api/include/sonori_client.h`。

AppKit 管理窗口生命周期与不抢焦点的胶囊；SwiftUI 渲染阵容、设置和引导。关闭全部窗口后恢复菜单栏常驻；宿主不另写声音继承、来源识别或网络供应商逻辑。

## 软件更新与关于系统

- `sonori-contract::update` 定义版本代数类型 `SemanticVersion`、安装渠道 `InstallChannel`、安装资格 `InstallEligibility` 与更新状态机 `UpdatePhase`。
- `sonori-app::updater` 实现独立后台更新器。网络请求限制 HTTPS 与 GitHub 官方域名（`semantic-craft/vibebuddy`）；解包前先核验 SHA-256，解包后严格校验 Developer ID 证书机构、公证与指定要求连续性，在同级 `.VibeBuddy-backups` 生成 `.zip` 备份并保留最近 3 份后执行同卷原子替换。
- `platforms/macos` 原生宿主通过主菜单「关于 VibeBuddy」「检查更新…」、状态栏右键菜单与菜单栏面板顶部更新提示条直达关于面板。`AboutSettingsView` 投影版本、程序包路径、渠道资格、开源许可与更新进度，对只读目录、本地 Apple Development 签名或非标准安装路径提供明确说明与版本页入口。

## 工程约束

- 不依赖 GPUI 或 WebView，不保留旧 Swift 业务实现、SQLite 导入器或虚拟无障碍树。
- 边界与测试基线由 `scripts/check-architecture.py` 校验。检查不改写受版本管理的文件。
- `scripts/check` 统一运行 Rust、Swift 和离线脚本回归；黄金向量在 `Tests/golden`。
- `bash scripts/build-app.sh` 将 Rust 静态库与原生宿主打包为 `dist/VibeBuddy.app`；签名身份与 Provisioning Profile 匹配（证书 SHA-1、有效期、设备 UDID 与 entitlements）统一由 `scripts/resolve-signing.py` 裁决。隔离运行、日常安装、健康诊断（`doctor`）与 Dock 清理（`clean-dock`）统一走 `scripts/app-lifecycle.py`，约束见 [AGENTS](../AGENTS.md)。
- 编译与打包产物留在忽略目录；源码树只保留现行代码、回归测试与产品文档。
