# Sonori 架构

Sonori 使用 Rust 内核、版本化 C ABI 与 macOS 原生 AppKit／SwiftUI 宿主。当前产品行为见 [DECISIONS](DECISIONS.md)，界面约束见 [DESIGN-SPEC](DESIGN-SPEC.md)，交付状态见 [HANDOFF](HANDOFF.md)。

## 状态与模块所有权

| 模块 | 职责 |
|---|---|
| `sonori-contract` | 跨模块类型、意图和不变量；不依赖其他工作区 crate |
| `sonori-domain` | 纯内存收件箱、设置、声音继承与播报规则；不做 I/O |
| `sonori-ingest` | 六个受支持平台的解码、Hook 安装、本机 HTTP 接收与文件来源读取 |
| `sonori-audio` | 语音供应商协议、摘要管道、PCM 播放队列 |
| `sonori-macos-sys` | Security、NaturalLanguage、语音与系统能力桥 |
| `sonori-app` | 启动、设置加载、常驻运行时、CLI 与隔离验收 |
| `sonori-host-api` | C ABI 生命周期、快照投影与用户意图派发 |
| `platforms/macos` | AppKit 菜单栏／窗口／胶囊／Dock 与 SwiftUI 内容 |

Rust 拥有业务状态。宿主通过 `SonoriBridge` 调用 `sonori_runtime_*` 接口，按 revision 变化读取 `WorkbenchSnapshot`，通过类型化意图修改状态。ABI 头文件在 `crates/sonori-host-api/include/sonori_client.h`。

AppKit 管理窗口生命周期与不抢焦点的胶囊；SwiftUI 渲染阵容、设置和引导。关闭全部窗口后恢复菜单栏常驻；宿主不另写声音继承、来源识别或网络供应商逻辑。

## 工程约束

- 不依赖 GPUI 或 WebView，不保留旧 Swift 业务实现、SQLite 导入器或虚拟无障碍树。
- Rust 文件最多 800 行，原生 Swift 文件最多 500 行；边界与测试基线由 `scripts/check-rust-migration.py` 校验。检查不改写受版本管理的文件。
- `scripts/check` 统一运行 Rust、Swift 和离线脚本回归；黄金向量在 `Tests/golden`，Cindy 共享 fixture 在 `Tests/fixtures/cindy`。
- `bash scripts/build-app.sh` 将 Rust 静态库与原生宿主打包为 `dist/Sonori.app`。隔离运行与日常安装统一走 `scripts/app-lifecycle.py`，约束见 [AGENTS](../AGENTS.md)。
- 开发产物留在忽略目录，现行状态只写 HANDOFF 与进度页；已完成的迁移队列、接力提示与验收流水账不留在源码树。
