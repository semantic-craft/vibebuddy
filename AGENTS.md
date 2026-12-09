# VibeBuddy 代理指南

VibeBuddy（原名 Sonori；Rust 内核 crate 沿用 `sonori-*` 命名）是常驻 macOS 菜单栏、为不同智能体配置声音并接收和播报回报的独立应用（含 iOS 伴随客户端）。设计边界与现行约定见 [架构说明](docs/ARCHITECTURE.md)、[现行决策](docs/DECISIONS.md)、[设计规范](docs/DESIGN-SPEC.md)、[安装说明](docs/INSTALL.md) 与 [术语表](GLOSSARY.md)。

## 目录地图

| 路径 | 职责 |
|---|---|
| `crates/sonori-contract/` | 跨模块代数类型、不变量与无障碍契约（无工作区上游依赖） |
| `crates/sonori-domain/` | 纯内存收件箱、说话者/音色继承与播报规则状态机 |
| `crates/sonori-macos-sys/` | AppKit／Security／自然语言与语音能力桥（钥匙串队列、`NLLanguageRecognizer` 等），不含交互 UI |
| `crates/sonori-ingest/` | 受支持平台解码器、本机 `/hook` HTTP 接收与 Hook 安装器 |
| `crates/sonori-audio/` | 语音供应商协议、摘要一次重写管道与连续 PCM 播放引擎 |
| `crates/sonori-host-api/` | 版本化 C ABI（`include/sonori_client.h`）：只读投影快照与 `UserIntent` 入口 |
| `crates/sonori-app/` | Rust 主程序入口、常驻运行时、CLI 生命周期与隔离 smoke 探针 |
| `platforms/macos/` | 原生 macOS 宿主：AppKit 菜单栏／胶囊／便签栈／Dock；SwiftUI 阵容墙、`LineupVoiceDrawerView`、设置与引导 |
| `platforms/ios/` | iOS 伴随客户端（CloudKit 播报收听） |
| `Tests/golden/` | 跨模块黄金测试向量集 |
| `docs/` | 现行架构、决策、设计规范与安装文档 |
| `scripts/` | 门禁校验、签名解析（`resolve-signing.py`）、打包、本机生命周期与离线回归脚本 |

## 构建、安装与隔离验收

在当前工作区根目录、非 login shell 中执行；所有测试默认使用 stub、fixture 与内存凭据：

```sh
scripts/check              # check-architecture.py（Rust 测试、行预算与黄金向量棘轮）、Swift 测试与离线脚本回归
bash scripts/build-app.sh  # 生成本机 ad-hoc 签名的 dist/VibeBuddy.app（不复制到 Applications）
```

更新本机日常 App 须用固定证书身份并走生命周期安装器（`scripts/resolve-signing.py` 严格校验签名证书 SHA-1 与 Provisioning Profile 匹配，拒绝 ad-hoc 签名以防止每次安装重弹窗索要钥匙串密码）；禁止从自身 shell 直接 `open` 日常 App，以免带入会话令牌或开发凭据：

```sh
SONORI_SIGN_IDENTITY=auto bash scripts/build-app.sh
python3 scripts/app-lifecycle.py install --app "$PWD/dist/VibeBuddy.app" --apply
python3 scripts/app-lifecycle.py doctor  # 只读自检日常包、签名/entitlements、LaunchServices、运行态、迁移与 Dock
python3 scripts/app-lifecycle.py start   # 不换构建只重启时，先退出日常 App 再运行
```

界面与首次引导验收统一使用隔离 QA 实例（固定 bundle ID `com.vibebuddy.mac.qa`、独占锁、进程独立临时偏好与内存凭据，退出与恢复均自清临时目录与 smoke 报告）：

```sh
python3 scripts/app-lifecycle.py run --preview lineup
python3 scripts/app-lifecycle.py run --preview onboarding
```

日常与安装后只从干净登录环境（`login_environment` 白名单变量核对）启动，不得引入未清洗的环境变量。

## 界面与无障碍约定

- 菜单栏常驻、关窗不退出；仅打开阵容（⌘L）或设置（⌘,）时显示 Dock 图标，全部关窗后恢复常驻。
- 顶部胶囊（`CapsulePanel`）与便签栈（`BulletinPanel`）必须继承 `ResidentOverlayPanel`，保持不抢焦点（`canBecomeKey == false`、`hidesOnDeactivate == false`）。
- 图标与状态提供 `.accessibilityLabel`／`.accessibilityValue` 与键盘焦点，不只靠颜色传意。
- 业务逻辑只依据模型枚举、类型与稳定身份（如 `SpeakerIdentity`、`PlaybackPhase`），绝不解析界面文案或用昵称作身份键；禁止引入 `WKWebView`、`loadHTMLString` 或 `curl`。

## 凭据、隔离与交付禁区

- `scripts/check` 禁止加载 `SONORI_DEVELOPMENT_CREDENTIALS` 或任何 `*_API_KEY`。
- 绝不读取、写入或试用真实 `~/.codex`、`~/.claude`、`~/.dsh` 数据与系统钥匙串条目；Hook 与来源开发仅使用仓库 fixture 与隔离临时目录。
- 不安装外部软件、crate 或系统声音；不在源码树留下过程报告、截图、日志或临时文档。
- 只在指定隔离 worktree 工作，仅通过分支与 squash PR 交付，绝不推送 `main` 或 force push；任务交付后删除临时 worktree 与分支。
