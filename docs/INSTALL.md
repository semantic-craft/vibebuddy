# 安装与开始使用

Sonori 适用于 macOS 14 及以上。安装包名称标明版本和架构：arm64 用于 Apple 芯片，x86_64 用于 Intel；不要使用不匹配的安装包。运行 App 不需要 Xcode、Swift、Python、源码或开发者个人凭据。

GitHub Release 的下载包（`Sonori-<版本>-<架构>-release.zip`）为 Developer ID 签名并经 Apple 公证，Gatekeeper 直接放行。本地 `scripts/package-distribution.sh` 生成的 **preview** 包是 ad-hoc 签名，不保证通过 Gatekeeper；系统阻止预览包时，请改用 Release 下载包。安装流程不要求关闭系统安全保护。

## 安装

1. 解压安装包，将 `Sonori.app` 拖入 `/Applications`（或自己的 `~/Applications`），再从该目录打开。安装包附带 `.sha256` 校验文件，可用系统 `shasum -a 256 -c <校验文件>` 核对下载完整性。
2. 首次打开出现「开始使用 Sonori」。尚未接入时可选择「稍后设置」，以后从「设置 › 通用 › 重新打开安装引导」继续。已有用户升级不强制重新引导。
3. 在引导的平台详情里安装 Hook：Claude Code 写 `~/.claude/settings.json`，Codex 写 `~/.codex/hooks.json`，Antigravity 写 `~/.gemini/config/hooks.json`（桌面 App 需 2.6.0 及以上），Grok Build 写 `~/.grok/hooks/sonori.json`，ZCode 写 `~/.zcode/cli/config.json`（CLI 与桌面 App 共用；安装同时打开 `hooks.enabled`，已显式关闭时 Sonori 不改动并提示先自行打开），都只增删 Sonori 自己的条目并先备份；DeepSeek Harness 在启用后只读监听 `~/.dsh/sessions` 的新增内容，无需插件。Sonori 借用已安装 Desktop 随附的 Node 解压 V4 JSONL，不启动模型、不加载 DSH 配置或凭据；正文只在内存中处理。启用或重启前的任务不补播，监听期间开始并完成的顶层任务才播报。旧 DSH 插件的 HTTP 请求返回 410，可从 DSH 移除。Antigravity 按钩子路径读一次该轮记录；Claude Code、Codex、Grok Build、ZCode 仍走 Hook。
4. 选择一个已确认智能体的系统声音并试听。只有你确认听到后才保存选择。系统声音免 API Key；云端声音以后在阵容与服务商设置中配置自己的凭据。
5. 新开一个会话并完成一条任务（装 Hook 前已开着的会话不会触发）。引导收到所选智能体的新回报后显示完成按钮。新回报接收与播放状态分别记录；队列暂停时需按继续。

## Grok Build：Hook 接入与中文播报

1. 打开「设置 › 平台 › Grok Build」，点击「安装 Hook」，确认 Hook 显示「已安装」并开启此平台接收。Grok Build 默认不接收，需主动启用。安装只修改 Sonori 自己的 Hook 文件，修改已有文件前先备份。
2. 默认文件是 `~/.grok/hooks/sonori.json`，包含 `UserPromptSubmit`（开场）和 `Stop`（完成回报）。在 Grok Build 新开会话，用 `grok inspect` 或会话里的 `/hooks` 核对已加载。Sonori 不读取 Grok 的会话文件；若 Grok 同时导入 Claude 的 Sonori Hook，同一轮会去重。
3. 在同页「平台默认」展开「选择默认音色」，音色选择器先选「中文」，再选已配置的服务商和具体音色。只切换语言筛选不会保存音色；要实际点选音色，例如已配置 Gemini 的用户可选 Aoede。
4. 把「朗读方式」设为「读摘要」，再把「朗读语言」设为「中文」。这一步决定摘要和开场使用的语言；音色列表的语言筛选与它是两个设置。读摘要需要已配置的摘要服务，云端音色也需要对应语音服务；智能体 Grok Build 与语音服务商 Grok 是独立配置。
5. 若希望每轮完成都播报，将「提示规则」设为「全部朗读」；保留「里程碑朗读」则只朗读符合里程碑规则的完成回报。在「设置 › 播报」确认任务开始与任务完成均开启，队列未暂停、勿扰和项目静音未开启，再运行一条真实任务。

平台默认与阵容中的平台声音同步。已有项目若单独配过音色或朗读选项，需在阵容中改为跟随平台，或为该项目单独选中文。安装或升级不会强制把其他平台改成中文。

使用自定义 `GROK_HOME` 时，Hook 文件应位于该目录的 `hooks/sonori.json`。App 只读取自身启动环境里的绝对路径 `GROK_HOME`；从 Finder 启动不一定继承终端变量。源码用户也可在仓库根目录运行以下命令，仅安装 Grok Build Hook：

```sh
python3 scripts/sonori-hooks.py install --agents grok-build --grok-home /absolute/path/to/grok-home
```

`Stop` 是 Grok 的停止检查点；其他 Hook 可以要求继续，若随后回复改变，Sonori 会再收到回报。短任务的完成回报若先于排队的开场到达，Sonori 会跳过过时开场。

## 登录时启动

安装到 Applications 后，在「设置 › 通用」打开「登录时启动 Sonori」。状态从 macOS 的 `SMAppService` 读取；若显示等待批准，点击「打开系统登录项设置」由你完成批准。关闭开关后回读系统状态，失败会明确显示，不伪装已关闭。隔离验收实例与未安装的开发产物不会注册登录项；preview 包正常安装后可由用户显式开启。

## 升级

退出 Sonori，用新版 App 替换 Applications 中旧 App，再打开。不要同时运行两个副本。应用保留 `com.sonori.agentvoice` 标识和 `~/Library/Application Support/Sonori` 数据目录；升级前可自行备份此目录。旧格式迁移在 Sonori 内完成，读取失败不会用空数据覆盖。升级后核对来源、声音和登录项状态。当前无自动更新服务。

## 卸载

先在「设置 › 通用 › 升级与卸载」点击「关闭登录项并退出」。只有系统确认登录项已关闭才退出；若失败，先在系统设置的「通用 › 登录项」确认移除 Sonori。然后把 Applications 中的 Sonori.app 移到废纸篓。

卸载 App 默认保留说话者、声音配置及 Sonori 自己的凭据；回报与队列只在进程内存中，退出即清空，便于重装。若你决定清空数据，可在 Finder 的「前往文件夹」打开 `~/Library/Application Support/Sonori`，先备份再移至废纸篓；偏好位于 `~/Library/Preferences/com.sonori.agentvoice.plist`。需要清理凭据时，在「钥匙串访问」中仅处理 Sonori 的 `com.sonori.agentvoice.text-service` 和 `com.sonori.agentvoice.voice.<provider>` 条目，不涉及其他 App。

## 发布者的签名与验收

本地开发使用 `bash scripts/package-distribution.sh` 生成 preview ZIP 与 SHA256。发版用 `bash scripts/notarize-release.sh`：把 `dist/Sonori.app` 复制后以 Developer ID（hardened runtime、时间戳）重签，经 `notarytool` 钥匙串配置（默认 `xw-notary`，可用 `SONORI_NOTARY_PROFILE` 覆盖）公证并 staple，再调用 `package-distribution.sh --release` 生成 release 包与 SHA256；后者会验证签名、公证票据与 Gatekeeper，不能把 ad-hoc 包标成 release。

开发者账号登录、证书授权和公证身份由发布者本人处理，不在聊天提供密码或凭据。按 Apple 的 [签名与公证流程](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)进行，结果写在发布 PR 里。最后还需在全新 macOS 用户账号验证安装 → 登录项开关 → 第一条真实回报 → 升级 → 关闭登录项并卸载；本机隔离样例不能替代此验收。

## 本机安装验收模式

经用户授权实际安装后，可用 `open -n ~/Applications/Sonori.app --args --installation-check` 检查安装和真实登录项。该模式使用进程独立临时收件箱、示例来源根目录、内存语音与文本凭据，并停止来源监控；登录项仍使用真实 SMAppService。界面会明确提示真实系统状态将被改变。不要同时运行日常 Sonori，也不要把该模式的来源或试听算作真实接入验收。退出后由普通方式启动恢复日常模式；真正退出登录后自动启动的验收由用户择时进行，不由代理强制注销当前桌面。

## Helios 的本机 1Password 版本

用户选择把开发凭据加载放进 App 启动过程时，在已审核且 `direnv allow` 的项目上构建：

```sh
bash scripts/build-development-app.sh /absolute/approved/project
```

项目 `.envrc` 使用 `.envrc.example` 的 XAI_API_KEY 白名单。构建不读取密钥，产物为 `dist/development/Sonori.app`；经授权安装此包后，Finder、Dock 可直接启动并从 1Password Environment 取得 Grok key，不需要单独 `.command`。依赖本机 direnv、项目 `.envrc` 和 1Password Environment；启动时若要求解锁，由用户在 1Password 完成。

App 内由 Sonori 自己在启动时运行 `direnv export json` 读取白名单 key（不再用 exec 启动器，否则 macOS 不显示菜单栏图标）。密钥仅进入 Sonori 进程内存；加载失败仍进入开发模式，Grok 设置提示解锁后重开，不使用钥匙串备用凭据。App 内仅保存非机密项目路径与 direnv 路径，不包含密钥。需要保留这一专用开发模式时沿用此构建入口；普通日常包按下方生命周期安装流程更新。普通构建仍生成不依赖这些工具的发行包，打包脚本拒绝分发本机专用包。

## 安装与验收后的启动入口收尾

构建脚本在完成后仅注销本工作区新产物的 LaunchServices 入口，保留 App 文件、签名及数据。日常启动请使用已安装路径。直接打开测试包可能再次注册；退出验收实例后运行：

```sh
python3 scripts/finish-app-registration.py --installed ~/Applications/Sonori.app --dry-run
python3 scripts/finish-app-registration.py --installed ~/Applications/Sonori.app
```

此命令只登记指定的日常安装并注销本工作区 `dist/Sonori.app`、`dist/development/Sonori.app`。系统级安装可指定 `/Applications/Sonori.app`。不会扫描其他工作区或清理全库，不改变 TCC、钥匙串或登录项。

已经明确退休的回滚包可逐个追加 `--retired-app ~/Applications/.Sonori-backups/<日期>/Sonori.app`；未明确归属的备份不要传入。运行中的验收包保持注册：显式安装收尾返回 2 提示稍后重试；构建钩子只提示，不把成功构建标为失败。进程检查失败则不修改注册。构建脚本中的注册收尾错误仅告警，不改变已成功的编译/签名结果；直接运行收尾命令仍返回非零以便排查。编译、签名或验签本身失败仍会中止构建。此注册收尾命令不负责复制或安装；更新 App 使用下方 `app-lifecycle.py install` 流程。

本机开发安装继续沿用 PR #63 的固定 Apple Development 身份，普通 preview 构建仍为 ad hoc。不要为去重修改现有安装的 bundle ID 或重签；测试与回滚证据仍保留。脚本离线回归：`python3 scripts/test-app-registration.py`。


## 开发、验收与本机更新的统一入口

日常运行只用 `~/Applications/Sonori.app`（或明确选择的 `/Applications/Sonori.app`）。
源码构建产物保留用于打包，不直接双击或用 `open dist/...` 运行。现有安装、身份、偏好、收件箱及钥匙串不由验收入口修改。

```sh
bash scripts/build-app.sh
python3 scripts/app-lifecycle.py run --preview lineup
python3 scripts/app-lifecycle.py run --preview onboarding
python3 scripts/app-lifecycle.py recover
```

`run-development.sh` 也转入同一隔离入口，不再通过 direnv 启动可读真实数据的普通包。
每次验收复制到用户私有临时目录，显示名为 Sonori QA，bundle ID 固定为 `com.sonori.agentvoice.qa`（便于保留电脑操作授权），数据与偏好按验收进程隔离，移除开发环境加载配置并重新 ad-hoc 签名。
固定启用 `--ui-smoke-test`，不透传任意 App 参数或 API 环境变量；这不验证日常签名、真实凭据或线上服务。
正常退出与 TERM/INT 会注销并删除本次包。包装进程被强杀后，App 持有继承锁；下一次 run/recover 只回收已退出且带所有权标记的会话，清理失败保留记录并报错。
未带标记的历史临时目录、其他工作区、手机模拟器包不自动扫描或删除。只有本流程拥有的 Mac 验收包受此管理。

本机安装分预览与执行，以下操作需要先自行退出日常 App；命令不会代为退出，`--apply` 装好后会自己启动新包。候选包必须用固定证书签名：普通包用 `SONORI_SIGN_IDENTITY=auto bash scripts/build-app.sh`（取钥匙串里第一个 Apple Development 身份，也可填具体身份名），1Password 开发包用 `build-development-app.sh`：

```sh
SONORI_SIGN_IDENTITY=auto bash scripts/build-app.sh
python3 scripts/app-lifecycle.py install --app "$PWD/dist/Sonori.app"
python3 scripts/app-lifecycle.py install --app "$PWD/dist/Sonori.app" --apply
```

安装入口拒绝 ad hoc 签名的包：ad hoc 的指定要求就是每次构建都会变的 cdhash，钥匙串和隐私授权认不出新包，每次安装后都会要求输入登录密码（#156、2026-10-19）。已安装包是证书签名时，换了签名身份的候选包也会被拒绝。不通过安装命令重签。不带 `SONORI_SIGN_IDENTITY` 的普通构建仍是 ad hoc，用于打包与验证。
默认不安装，`--apply` 才复制。另一标准安装位置已有包（含软链）时拒绝，迁移需单独处理；路径别名规范化后检查运行状态。运行中的目标拒绝替换；旧包先保存为 `.Sonori-backups/<UUID>.zip`，不再新增可注册的回滚 App 目录。
新包先暂存并验签，注册失败恢复旧包；不会修改应用数据或偏好，不自动开启登录项。
安装成功后注销源构建包入口，清理失败明确报错（此时新版可能已经安装，不能把错误当作没有安装）。
随后只用正常登录启动的那组变量 `open` 新包：HOME、USER、LOGNAME、SHELL、系统的用户 TMPDIR、launchd 的 SSH_AUTH_SOCK、固定 PATH。LaunchServices 会把打开者的环境交给 App，从终端或代理 shell 直接 `open` 会把会话令牌、开发凭据和 `PNPM_HOME` 一类工具变量带进去。启动后用 `ps -E` 按变量名核对，除这些和 launchd 给每个 App 加的变量外还有别的，就只报变量名并返回非零；这时 App 已装好并在运行，退出后从 Finder 启动即可。
不换构建、只想重启日常 App 时，先自行退出，再运行 `python3 scripts/app-lifecycle.py start`：它只认 `~/Applications` 或 `/Applications` 里唯一的那个日常 App，用同一组变量启动并同样核对。App 还在运行时拒绝：此时 `open` 只会把它提到前面，并不重新启动。
已有的回滚目录不自动迁移；需要恢复时先解压到明确临时目录，再通过同一安装入口选择该包。
手工打开其他 App 副本仍可能重新注册，系统注册表不是永久封禁名单；统一入口和下面的检查是仓库支持的防复发路径。

离线回归：`python3 scripts/test-app-lifecycle.py` 与 `python3 scripts/test-app-registration.py`。


## Cindy 接入

Cindy 通过独立的 Sonori 插件发送最终回复。插件源码位于 [plugins/cindy](../plugins/cindy)，目标宿主为 Cindy 0.1.124 起。Sonori 0.13.0 起的 Release 提供 `sonori-reports-0.1.0.cindy` 与 `.sha256`；下载后先核对校验文件。

1. 使用 Release 附带的插件包；维护者重新打包时，在 Cindy 的 Forge 环境中对源码目录调用 `ghost_forge_pack`，不手工压缩代替官方校验。
2. 在 Cindy 导入生成的 `.cindy` 包并启用。按宿主显示确认读取回复和 Node 工作进程能力；不需要提供模型密钥，也不需要在聊天里粘贴 Sonori 令牌。
3. 启动 Sonori 0.13.0 或以上版本，在「设置 › 平台」启用 Cindy。使用同一平台说话者设置音色和播报方式。

插件只在本机发送一次回报；Sonori 没运行、来源关闭或请求失败时不补送，Cindy 回复照常完成。worker 只读取本用户 Sonori 的 `hook-token`，不使用 Cindy 的语音或模型凭据。不要更改共享令牌来停用插件，在 Cindy 停用插件或在 Sonori 关闭 Cindy 来源即可。

本接入不订阅思考、工具调用或任务开始，也不读取 Cindy 数据库。出口事件的投递 ID 只能识别同次投递；Cindy 重新生成 hook 或其他来源同时回报时，不保证跨来源去重。本机 0.1.0 包已由官方 Forge 校验打包并安装启用；本机 Codex 引擎短任务已确认收件与 Gemini 播放完成，其他引擎与跨来源去重仍有边界，当前状态以 [HANDOFF](HANDOFF.md) 为准。
