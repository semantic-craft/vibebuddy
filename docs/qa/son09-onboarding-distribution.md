# SON-09 安装引导与独立分发验收

日期：2026-10-12。基线：M6 PR #21 已 squash 合并为 `bcd014fd05e78711b04f5a0262f85b9eb48eb47c`。本轮仅 SON-09，关联 #8，不关闭真实来源与发布验收。

## 实现与结果

- 首次空收件箱自动打开引导；旧用户不强制重走，稍后设置及完成状态持久化，通用设置可重新打开。
- 来源扫描默认关闭，用户明确确认后接入。系统声音试听成功发起后才允许确认；忙碌或音色缺失不开放确认。绑定必须符合 bot／全局有效朗读语言。
- 完成条件是选定 bot 在保存声音以后收到的新回报。历史导入、保存前已有回报、其他 bot、旧版未标注记录均不能代替该条件。
- 独立登录项通过 SMAppService 读取真实状态；等待系统批准不能显示已启用。仅 Applications 中运行的正式实例允许注册；关闭失败保留状态，卸载准备失败不退出。隔离预览用替身，不注册登录项。
- 构建版本为 0.2.0 (2)，产出 arm64 preview ZIP、安装卸载说明和 SHA-256。正式打包入口拒绝 ad-hoc 签名，并要求 Developer ID、已附公证票据及 Gatekeeper 检查通过。

## 自动化证据

| 检查 | 结果与证据 |
|---|---|
| 完整 `swift test` | 129 XCTest，8 个既有 opt-in 跳过，0 失败；46 Swift Testing 通过，[日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/tests.log) |
| 引导与登录项回归 | 6 项通过，涵盖重启、历史/他人回报排除、试听忙碌、语言冲突及登录项失败状态，[日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/onboarding-tests.log) |
| 语言冲突修复 | 修复前出现 2 个断言失败，[红灯](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/language-regression-before.log)；修复后全套通过 |
| release 构建与 preview 包 | [打包日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/package.log)、[ZIP 校验值](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/package-sha256.txt)；解压到仓库外后 codesign strict 校验通过 |
| 正式分发门禁 | ad-hoc 包被 `--release` 拒绝，exit 1，[日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/release-gate.log) |
| 验收代码身份 | [Sources 与脚本 SHA-256](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/source-sha256.txt) |

本次使用正常宿主构建与测试，非 sandbox 绕行。未加载真实开发凭据、未调用收费语音或模型服务。

## 原生界面演练

解压后的 App 使用 `--ui-smoke-test --onboarding-preview`，PID 79287，数据与来源均位于该进程临时目录。通过原生 UI 操作确认：扫描默认关闭 → 显式连接样例 → 试听忙碌时确认框保持禁用 → 停止后重试试听 → 模拟确认 → 等待新回报 → 追加样例回报 → 完成后打开阵容。[结构化记录](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/onboarding-ui.json) 包含持久化完成状态与历史/新回报标记。

试听确认由自动化在明确标注的隔离预览中模拟，不代表用户已听到或认可音色。样例新回报经过实际来源轮询与收件箱路径，但不代表真实 Codex/Cursor/AG/Yobiru 来源验收。

随后以同一解压包运行标准 `--ui-smoke-test --lineup-preview`，PID 82262，47/47 原生检查通过（[原始 JSON](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/native-smoke.json)）。解压二进制与已打包 release 构建逐字节相同，SHA-256 为 `d9db5ff81128d4f0086fc3c615bd4ee24005579ab49d1013f5acbf6724b4e2b4`。两个本轮验收实例均已退出。

## 未完成的正式验收

1. 全新 macOS 用户，从安装包启动到第一条真实来源回报；无需源码、Swift/Xcode 或个人开发配置。
2. 用户真实试听、权限或来源登录交接，以及可选服务凭据体验。
3. Applications 实际安装、登录项启用/批准/停用、退出登录后重启，以及升级/卸载演练。本轮未安装 App、未更改系统登录项。
4. Developer ID 签名、公证、Gatekeeper 首次下载与隔离属性验收；证书和开发者账号由用户处理。当前 ZIP 是本机 preview，不是正式发行版。
5. Intel 构建与独立机器兼容性；本轮仅 Apple Silicon macOS 宿主。

安装、升级、卸载及签名交接见 [安装说明](../INSTALL.md)。#8 保持开放，#9 承接真实发布矩阵；不可用工程检查代替以上验收。

## PR #22 复核修补（2026-10-12）

固定基线 `bcd014f`、初始 head `bb16425`：规范轴无硬违规；规格轴发现系统设置改变登录项后会保留旧提示，已修复。回归验证同时要求系统刷新清旧提示、操作失败保留新错误。随后补充 `--installation-check`，临时收件箱、fixture 来源根目录、禁轮询、内存语音/文本凭据、独立偏好，登录项仍走真实 SMAppService。两轴复核增量无阻断；验收仅操作登录项与窗口，不手动选择来源文件。

当前用户明确授权实际安装与登录项验收，覆盖项目默认不安装的约束；不改变长期规则。保留旧 App 供恢复，不操作真实来源与凭据。注销当前桌面和全新账号验收交用户择时进行。后续实际安装证据单独记录，不能由该模式推断登录后自动启动已通过。

修补后完整测试仍为 129 XCTest（8 既有跳过）、46 Swift Testing，0 失败（[日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/review-tests.log)）；[打包](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/review-package.log)、[代码身份](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/review-source-sha256.txt)、[新包校验](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/review-package-sha256.txt)。[首次红灯日志](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/review-refresh-before.log)中第 27 行断言复现旧提示；第 31 行最初误要求失败后也清提示，已修正为必须保留失败错误，最终两项均通过。

修补后 PID 93683 的 47/47 原生检查通过（[JSON](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/review-native-smoke.json)），实际窗口可见且已退出。

并发状态核实：PR #22 在修补推送前已由另一执行端于 2026-10-12 19:48 squash 合并原 head `bb16425`，主线为 `acce4b9`。本轮不重复合并；修补在该主线上单独交付。上述测试所验源文件 SHA-256 保持相同。

## 本机实际安装与登录项（2026-10-12）

PR #22 已合并 `acce4b9`，复核补丁 [PR #23](https://github.com/semantic-craft/sonori/pull/23) 已合并 `7462087`。安装的是该源码对应的 0.2.0 (2) arm64 App，签名及二进制身份核对通过。旧版 build 1 已保留 ZIP 备份，原位置 `~/Applications/Sonori.app` 已替换；日常收件箱的大小/修改时间前后相同，未读取其内容。

通过真实原生 UI 和 SMAppService 验证：安装启动 → 开启登录项 → 退出并重开读到启用 → 关闭读到不启动 → 再开启 → 点击“关闭登录项并退出” → 确认进程退出 → 重开仍为不启动。[结构化记录](https://github.com/semantic-craft/sonori/blob/docs-archive-20261019/docs/qa/son09-evidence/installed-login-item.json)。三个进程 96063、96961、97592 均使用 `--installation-check`，没有来源连接/回报，来源与凭据保持隔离，登录项操作是真实系统操作。未遇到账号或系统批准提示。

本机 App 替换、启动、注册/移除、跨进程读回及卸载前注销登录项已通过。未移除最终安装的 App；未宣称全新账号、真实回报/听感、跨版本数据迁移或注销登录后的自动启动已通过。登录项最终关闭。系统登录重启会中断当前桌面，交用户保存工作并择时验收；正式公证分发仍待发布者身份。

用户已明确选择“稍后再做，先保留验收记录”；注销后自动启动保留待验。本次验收实例全部退出，新版 App 保留安装、登录项保持关闭。
