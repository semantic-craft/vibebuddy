# 安装与开始使用

VibeBuddy 适用于 macOS 14 及以上。安装包名称标明版本和架构：arm64 用于 Apple 芯片，x86_64 用于 Intel；不要使用不匹配的安装包。运行 App 不需要 Xcode、Swift、Python、源码或开发者个人凭据。

GitHub Release 的下载包（`VibeBuddy-<版本>-<架构>-release.zip`）为 Developer ID 签名、内嵌匹配的 Direct Provisioning Profile 与 CloudKit/Keychain entitlements，并经 Apple 公证，Gatekeeper 直接放行。本地 `scripts/package-distribution.sh` 生成的 **preview** 包是 ad-hoc 签名，不保证通过 Gatekeeper；系统阻止预览包时，请改用 Release 下载包。安装流程不要求关闭系统安全保护。

## 安装

1. 解压安装包，将 `VibeBuddy.app` 拖入 `/Applications`（或自己的 `~/Applications`），再从该目录打开。安装包附带 `.sha256` 校验文件，可用系统 `shasum -a 256 -c <校验文件>` 核对下载完整性。
2. 首次打开出现「开始使用 VibeBuddy」。尚未接入时可选择「稍后再说」，以后从阵容窗口（⌘L）的「接入引导」继续。已有用户升级不强制重新引导。
3. 在引导的平台详情里安装 Hook：Codex 写 `~/.codex/hooks.json`，Antigravity 写 `~/.gemini/config/hooks.json`（桌面 App 需 2.6.0 及以上），都只增删 VibeBuddy 自己的条目并先备份；DeepSeek Harness 在启用后只读监听 `~/.dsh/sessions` 的新增内容，无需插件。VibeBuddy 由 Rust 读取 V4 JSONL，压缩块由内置 zstd 解压库在进程内直接解压（无需安装 DeepSeek Harness 桌面应用或外部 Node），不启动模型、不加载 DSH 配置或凭据；正文只在内存中处理。启用或重启前的任务不补播，监听期间新增完成的顶层回合或需确认事件才播报。旧 DSH 插件的 HTTP 请求返回 410，可从 DSH 移除。Antigravity 按钩子路径读一次该轮记录；Codex 仍走 Hook。
4. 选择一个已确认智能体的系统声音并试听。只有你确认听到后才保存选择。系统声音免 API Key；云端声音以后在阵容与服务商设置中配置自己的凭据。
5. 新开一个会话并完成一条任务（装 Hook 前已开着的会话不会触发）。引导收到所选智能体的新回报后显示完成按钮。新回报接收与播放状态分别记录；队列暂停时需按继续。

## 登录时启动

将正式安装的 `VibeBuddy.app` 放入 `/Applications` 或 `~/Applications` 后，可在「设置 › 通用」开启「登录时自动启动 VibeBuddy」，由 macOS `SMAppService.mainApp` 直接注册系统登录项并实时回读系统状态。若系统返回等待批准（`requiresApproval`），界面不会误报为已启用，并会提示一键打开「系统设置 › 通用 › 登录项与扩展」完成放行（回到应用时自动刷新状态）。隔离验收实例与未安装的开发产物均不会向系统注册登录项。

## 升级与从旧版 Sonori 迁移

退出正在运行的应用，用新版 `VibeBuddy.app` 替换 Applications 中的旧包，再重新打开；不要同时运行两个副本。应用标识为 `com.vibebuddy.mac`，数据目录为 `~/Library/Application Support/VibeBuddy`。

从旧版 Sonori 升级时，VibeBuddy 会自动无损迁移以下资产，且保留旧版 `~/Library/Application Support/Sonori` 目录以便回滚，不覆盖已有的新版状态：

- **设置与说话者**：首次启动自动从旧版 `Sonori/state.json` 迁入 `VibeBuddy/state.json`，读取失败不以空配置覆盖。
- **钥匙串凭据**：检测到旧版 `com.sonori.agentvoice.credentials` 时，后台静默启动不阻塞读取；在「设置 › 语音服务商」点击「一键迁入 / 重新读取全部密钥」并批准一次系统钥匙串提示（最多等待 60 秒）即可将全部云端密钥无损迁入 `com.vibebuddy.mac.credentials`（名称 `VibeBuddy Credentials`）。
- **平台 Hook**：安装或刷新 Hook 时自动切换到 `VibeBuddy/bin/vibebuddy-hook.sh` 与 Antigravity `vibebuddy` 分组，并清理旧版 Sonori 条目。
- **遗留 Dock 图标**：如 Dock 中残留旧版 Sonori 磁贴，可运行 `python3 scripts/app-lifecycle.py clean-dock` 预览，加 `--apply` 自动备份 Dock 配置后移除（或 `--mode replace` 原位替换）。

应用内置 GitHub Releases 自动检查与更新功能（`semantic-craft/vibebuddy`）。更新流程仅使用 HTTPS 安全连接，解包前先核对 SHA-256 摘要，解包后校验 Developer ID 代码签名、公证有效性与指定要求一致性，并在同级 `.VibeBuddy-backups` 目录下保留最近 3 份 `.zip` 归档备份。安装在可写的 `/Applications` 或 `~/Applications` 且持有 Developer ID 签名的正式版本支持在应用内下载、通过 `.sonori-install.lock` 互斥替换并在干净登录环境中重启。只读目录、未安装路径、双重安装冲突、Ad-hoc 签名或本地 Apple Development 开发构建会锁定应用内原位替换，并提供跳转 GitHub Releases 页面或执行 `build-app.sh` 的明确指引，避免破坏本地钥匙串授权。

## 卸载

先在「设置 › 通用」关闭登录时启动并在菜单栏点击「退出 VibeBuddy」（必要时在系统设置「通用 › 登录项与扩展」核对移除），再把 Applications 中的 `VibeBuddy.app` 移到废纸篓。

卸载 App 默认保留说话者、声音配置及 VibeBuddy 自己的凭据；回报与队列只在进程内存中，退出即清空，便于重装。若你决定清空数据，可在 Finder 的「前往文件夹」打开 `~/Library/Application Support/VibeBuddy`（以及如仍保留的旧版 `~/Library/Application Support/Sonori`），先备份再移至废纸篓；偏好位于 `~/Library/Preferences/com.vibebuddy.mac.plist`。需要清理凭据时，在「钥匙串访问」中仅处理 `com.vibebuddy.mac.credentials`（名称 `VibeBuddy Credentials`）以及可能残留的旧版 `com.sonori.agentvoice.*` 条目，不涉及其他 App。

## 发布者的签名与验收

本地开发使用 `bash scripts/package-distribution.sh` 生成 preview ZIP 与 SHA256。发版用 `bash scripts/notarize-release.sh`：经 `scripts/resolve-signing.py` 解析 Developer ID 证书与匹配的 Direct Provisioning Profile（强校验证书 SHA-1、有效期与 bundle ID），把 `dist/VibeBuddy.app` 复制后嵌入 Profile 并以 Developer ID（hardened runtime、时间戳、CloudKit/Keychain entitlements）重签，核验签名与 entitlements 完整后经 `notarytool` 钥匙串配置（默认 `xw-notary`，可用 `SONORI_NOTARY_PROFILE` 覆盖）公证并 staple，再调用 `package-distribution.sh --release` 生成 release 包与 SHA256；后者会验证签名、公证票据与 Gatekeeper，不能把 ad-hoc 包标成 release。

开发者账号登录、证书授权和公证身份由发布者本人处理，不在聊天提供密码或凭据。按 Apple 的 [签名与公证流程](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)进行，结果写在发布 PR 里。最后还需在全新 macOS 用户账号验证安装 → 第一条真实回报 → 升级 → 卸载；本机隔离样例不能替代此验收。

## 本机安装验收模式

经用户授权实际安装后，可用 `open -n ~/Applications/VibeBuddy.app --args --installation-check` 在隔离收件箱与内存凭据下检查已安装 App 启动表现（停止来源监控）。不要同时运行日常 VibeBuddy，也不要把该模式的来源或试听算作真实接入验收。退出后通过 `app-lifecycle.py start` 或 Finder 恢复日常模式。

## 安装与验收后的启动入口收尾

构建脚本在完成后仅注销本工作区新产物的 LaunchServices 入口，保留 App 文件、签名及数据。日常启动请使用已安装路径。直接打开测试包可能再次注册；退出验收实例后运行：

```sh
python3 scripts/finish-app-registration.py --installed ~/Applications/VibeBuddy.app --dry-run
python3 scripts/finish-app-registration.py --installed ~/Applications/VibeBuddy.app
```

此命令只登记指定的日常安装并注销本工作区 `dist/VibeBuddy.app`。系统级安装可指定 `/Applications/VibeBuddy.app`。不会扫描其他工作区或清理全库，不改变 TCC、钥匙串或登录项。

已经明确退休的回滚包可逐个追加 `--retired-app ~/Applications/.VibeBuddy-backups/<日期>/VibeBuddy.app`；未明确归属的备份不要传入。运行中的验收包保持注册：显式安装收尾返回 2 提示稍后重试；构建钩子只提示，不把成功构建标为失败。进程检查失败则不修改注册。构建脚本中的注册收尾错误仅告警，不改变已成功的编译/签名结果；直接运行收尾命令仍返回非零以便排查。编译、签名或验签本身失败仍会中止构建。此注册收尾命令不负责复制或安装；更新 App 使用下方 `app-lifecycle.py install` 流程。

脚本离线回归：`python3 scripts/test-app-registration.py`。

## 开发、验收与本机更新的统一入口

日常运行只用 `~/Applications/VibeBuddy.app`（或明确选择的 `/Applications/VibeBuddy.app`）。
源码构建产物保留用于打包，不直接双击或用 `open dist/...` 运行。现有安装、身份、偏好、收件箱及钥匙串不由验收入口修改。

```sh
bash scripts/build-app.sh
python3 scripts/app-lifecycle.py run --preview lineup
python3 scripts/app-lifecycle.py run --preview onboarding
python3 scripts/app-lifecycle.py recover
```

每次验收复制到用户私有临时目录，显示名为 VibeBuddy QA，bundle ID 固定为 `com.vibebuddy.mac.qa`（便于保留电脑操作授权），数据与偏好按验收进程隔离，移除开发环境加载配置与嵌入式 Profile 并重新 ad-hoc 签名。
固定启用 `--ui-smoke-test`，不透传任意 App 参数或 API 环境变量；这不验证日常签名、真实凭据或线上服务。
正常退出与 TERM/INT 会注销并删除本次包。包装进程被强杀后，App 持有继承锁；下一次 run/recover 只回收已退出且带所有权标记的会话，清理失败保留记录并报错。
未带标记的历史临时目录、其他工作区、手机模拟器包不自动扫描或删除。只有本流程拥有的 Mac 验收包受此管理。

本机安装分预览与执行，以下操作需要先自行退出日常 App；命令不会代为退出，`--apply` 装好后会自己启动新包。候选包必须用固定证书签名，用 `SONORI_SIGN_IDENTITY=auto bash scripts/build-app.sh`（由 `scripts/resolve-signing.py` 按证书 SHA-1 与设备 UDID 优先匹配 Developer ID + Direct Profile，其次匹配 Apple Development + Dev Profile，也可显式指定证书名或 SHA-1）：

```sh
SONORI_SIGN_IDENTITY=auto bash scripts/build-app.sh
python3 scripts/app-lifecycle.py install --app "$PWD/dist/VibeBuddy.app"
python3 scripts/app-lifecycle.py install --app "$PWD/dist/VibeBuddy.app" --apply
python3 scripts/app-lifecycle.py doctor
python3 scripts/app-lifecycle.py clean-dock --mode remove --apply
```

安装入口拒绝 ad hoc 签名的包：ad hoc 的指定要求就是每次构建都会变的 cdhash，钥匙串和隐私授权认不出新包，每次安装后都会要求输入登录密码。已安装包是证书签名时，换了签名身份的候选包也会被拒绝。不通过安装命令重签。不带 `SONORI_SIGN_IDENTITY` 的普通构建仍是 ad hoc，用于打包与验证。
默认不安装，`--apply` 才复制。另一标准安装位置已有包（含软链）时拒绝，迁移需单独处理；路径别名规范化后检查运行状态。运行中的目标拒绝替换；旧包先保存为 `.VibeBuddy-backups/<UUID>.zip`，不再新增可注册的回滚 App 目录。
新包先暂存并验签，注册失败恢复旧包；不会修改应用数据或偏好。
安装成功后注销源构建包入口，清理失败明确报错（此时新版可能已经安装，不能把错误当作没有安装）。
随后只用正常登录启动的那组变量 `open` 新包：HOME、USER、LOGNAME、SHELL、系统的用户 TMPDIR、launchd 的 SSH_AUTH_SOCK、固定 PATH。LaunchServices 会把打开者的环境交给 App，从终端或代理 shell 直接 `open` 会把会话令牌、开发凭据和 `PNPM_HOME` 一类工具变量带进去。启动后用 `ps -E` 按变量名核对，除这些和 launchd 给每个 App 加的变量外还有别的，就只报变量名并返回非零；这时 App 已装好并在运行，退出后从 Finder 启动即可。
不换构建、只想重启日常 App 时，先自行退出，再运行 `python3 scripts/app-lifecycle.py start`：它只认 `~/Applications` 或 `/Applications` 里唯一的那个日常 App，用同一组变量启动并同样核对。App 还在运行时拒绝：此时 `open` 只会把它提到前面，并不重新启动。
日常状态与升级完整性随时可通过 `python3 scripts/app-lifecycle.py doctor`（支持 `--json`）只读核查七项不变量：日常单包、严格签名与 Profile/entitlements 一致、LaunchServices 干净、运行进程与 `127.0.0.1:9876` 监听、状态迁移、Dock 无旧磁贴、旧版回滚目录完好。
已有的回滚目录不自动迁移；需要恢复时先解压到明确临时目录，再通过同一安装入口选择该包。
手工打开其他 App 副本仍可能重新注册，系统注册表不是永久封禁名单；统一入口和下面的检查是仓库支持的防复发路径。

离线回归：`python3 scripts/test-app-lifecycle.py` 与 `python3 scripts/test-app-registration.py`。
