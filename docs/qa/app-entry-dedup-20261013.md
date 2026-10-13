# App 启动入口去重验证（2026-10-13）

修复范围：只改变 LaunchServices 的精确路径注册，不复制、删除、重签、启动 App，不访问用户数据库、凭据或 TCC。当前安装沿用 PR #63 的固定 Apple Development 身份。

## 验证

- `python3 scripts/test-app-registration.py`：9 项离线测试通过。覆盖安装路径登记和两个输出注销、运行包保留、构建钩子正常返回、进程检查拒绝时无修改、不同 bundle ID 拒绝、安装包不得作为退休包、输出软链拒绝、主目录软链规范化、dry-run 与显式回滚包范围。
- `bash -n scripts/build-app.sh scripts/build-development-app.sh` 与 `git diff --check` 通过。
- Helios 上真实安装和显式历史备份的 dry-run 通过，只列出命令、不执行。
- 用脚本 dry-run 检查正在运行的 `~/Projects/sonori/dist/Sonori.app`（PID 20775），输出 `Kept running acceptance entry`、返回 2，没有安排对该路径的注销。安装收尾因存在活跃包返回待处理；构建钩子对此仅提示、返回 0。
- 本机 `/bin/ps -p 20775 -o pid=,comm=` 返回完整可执行路径，`ucomm=` 返回短名 `Sonori`。保留 `comm`，避免读取带敏感参数的完整命令行。

## 本机清理结果与边界

此前失效记录已定向清理。开发输出与已明确的历史回滚入口本轮各执行一次 `lsregister -u`，两个调用成功；App 文件均保留。复核剩余日常安装 `~/Applications/Sonori.app` 和正在验收的普通 `dist` 两条。`NSWorkspace.urlForApplication(withBundleIdentifier:)` 默认解析至日常安装。

普通 `dist` 仍处于 owner 验收，因此本轮保留其入口，不终止进程。退出验收后再运行安装收尾命令。打开测试包可能重新注册，不能将一次清理视为永久禁用系统发现。Swift 源码未改，未重建或启动真实 App；离线脚本检查不是完整产品回归或构建端到端验收。

## 只读评审

AGY 初次 120 秒超时，未计通过。延长等待后的评审返回三项发现：构建 hook 返回 2 与主目录软链路径比较已修复；`comm` 仅返回短名的判断由上述本机直接证据排除。修订复评返回“无剩余发现”。该结论与上述本地测试、真实只读进程检查一并记录，不代替完整产品验收。
