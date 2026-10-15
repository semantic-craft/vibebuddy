# 验收清理修复（2026-10-15）

范围：验收会话的临时目录/偏好生命周期，以及注册清理失败后漏项。
正式应用、正式数据、权限与钥匙串不在自动清理范围。

- 回归：注册收尾两资源的首项失败在旧实现上跳过次项，修复后继续次项并保留首错。
- 会话：VerificationSessionTests 检查正常清理、重复清理、活跃锁保留、弃置会话回收及标记变化拒绝；未标记路径保留。
- 验收偏好使用内存 UserDefaults 替身，避免 cfprefsd 清空后延迟重建空 plist。
- 正常退出与 SIGTERM/INT 清理；SIGKILL 无法执行退出代码，下一轮隔离启动通过标记与独占锁回收。
- `--data-directory` 是调用方所有，不由会话清理；隔离默认偏好也覆盖 Edge/Korean/live-chain 入口。
- 验收结果与历史清理的精确提交、运行和前后证据在本机外置材料及 PR 正文中记录。
- 未运行真实供应商、未读取真实凭据，不将脚本/原生 smoke 结果视为声音质量验收。

原生生命周期复验：先打包，再运行 `python3 scripts/test-verification-lifecycle.py --evidence NEW_EXTERNAL_DIRECTORY`，依次检查正常 SIGTERM、硬中断后的下一轮回收和调用方目录保留。它只启动本工作区的隔离 App，不读真实凭据或安装 App。
