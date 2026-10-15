# 开发、验收与安装入口验证（2026-10-15）

基线 `5c290fde529fd5b7ffa7642cc7a1cdb589a95aff`；本 PR 只改脚本、入口说明与教训，无 Swift 行为改动。

## 原因与回退证明

构建钩子在验收启动之前注销；后续直接打开同名包会重新注册，临时目录和其他工作区不在钩子覆盖范围。历史记录中还发现同名手机模拟器入口。本轮统一的是本仓库 Mac 开发流程，不修改手机项目。

`EntryContractTests` 在临时目录还原 main 的 README、AGENTS、HANDOFF 和旧启动脚本后失败，见 [before.txt](before.txt)。当前公共入口检查及 9 项生命周期行为检查通过，共 10 项；既有注册脚本 14 项通过。新检查是可重跑的本地门禁，没有新增云端 CI。

## 真实使用情况

- `bash scripts/build-app.sh` 编译、打包、签名完成；旧注册钩子对未注册输出返回 -10814，仅警告。构建未安装到 Applications。
- 最终生命周期脚本的两轮原生检查见 [native-final/result.json](native-final/result.json)：正常退出、强杀包装进程后保护活跃子进程、子进程退出后的恢复均通过。对真实 QA 包显式执行 LaunchServices 注册，随后核对注册表中路径消失及包目录删除；没有将“进程退出”当作“入口消失”。
- 两轮各 47 项原生 smoke 通过、1 项搜索焦点因宿主未授予前台/keyWindow 跳过。没有完整鼠标、VoiceOver、浅深视觉或人耳验收。
- 日常安装的二进制 SHA256 前后相同；续接时日常 App 已不在进程列表，前后 PID 集合均为空。上轮曾验证 PID 52189 保持运行，但其临时证据在断线续接后消失，因此不作为本次最终附件。代理未启动、停止或替换日常 App，未读写其收件箱、偏好或钥匙串。
- 安装使用临时 home 和真实构建包，实际执行 ditto、codesign、ZIP 创建与解压完整性检查；LaunchServices 安装注册用替身。成功后旧标记只在 ZIP 中保留；注入注册失败后旧标记恢复，见 [install-fixture.json](install-fixture.json)。未在日常目录执行 --apply，不声称真实安装验收完成。

## 重放

```sh
python3 scripts/test-app-lifecycle.py
python3 scripts/test-app-registration.py
bash scripts/build-app.sh
python3 scripts/test-app-lifecycle-native.py --evidence /tmp/sonori-lifecycle-new-run
python3 scripts/test-verification-lifecycle.py --evidence /tmp/sonori-verification-new-run
```

证据目录须不存在。后一个脚本验证临时数据正常清理、硬中断恢复、调用者目录保留，也已迁移至同一 QA 包所有权逻辑；三轮通过，见 [verification/PASS.json](verification/PASS.json)。

## 边界

安装预览和源包校验不等于生产安装。普通复制／注册失败有回退；安装进程在替换窗口被 SIGKILL 或断电没有自动事务恢复，压缩备份仍保留，应先核对现场再恢复，不盲目重跑。验收入口的异常恢复已单独验证。

任意手工打开副本仍可被 macOS 注册；不通过全局重置、监控其他项目或删除未知包来阻止。旧回滚目录保留，后续安装只产生 ZIP 备份。当前日常安装仍保持原签名、身份和配置。


## PR #105 审阅补验

双轴审阅：Standards 发现独立清理首错中止、原生报告可能过期／失败；Spec 发现第二标准安装目录可产生重复 App、路径别名绕过运行检查，并独立确认报告问题。共 4 个不同问题均修复。复核补入 `ps` 的 CalledProcessError 分支，避免它跳过后续清理或覆盖原安装异常。

- [第一轮回退](review-before.txt)：原行为在新回归下失败；原生报告读取只抽出与旧主流程相同的读取逻辑后验证，不把缺少函数造成的错误当行为回归。
- [进程查询回退](review-probe-before.txt)：1 项失败、1 项错误；[修复后](review-after.txt) 20 项通过，[既有注册](review-registration.txt) 14 项通过。
- 最终两轮原生重放各47项通过、1项焦点跳过；注册／退出／强杀恢复回读成功，日常二进制哈希和进程集合未变，见 [review-native/result.json](review-native/result.json)。只启动临时 QA 包，不安装或启动日常 App。此轮无需重建 Swift，复用 PR 内记录的 0.4.0 构建产物；本次修改仅脚本、文档和测试。
- 安装保护、失败恢复使用临时 fixture 与进程／注册替身，不进行日常目录安装。无生产配置、数据、钥匙串访问。
