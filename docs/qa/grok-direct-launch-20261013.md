# Grok 普通打开 App 验收

用户追加要求：直接打开 Sonori 就能使用 Grok，密钥仍保存在 1Password。基于 `e2723e0`，仅增加可选的本机开发打包入口，不改普通发行包的 Keychain 行为。

## 实现

- 本机包的 CFBundleExecutable 为内置启动器；每次通过 direnv 重新加载已批准项目 `.envrc` 的白名单，清除继承的旧 XAI key 和 direnv 状态，随后 exec 原生 Sonori。
- 构建时只写入项目路径与 direnv 路径；不取钥、不读 FIFO、不输出导出内容。原生运行体及 bundle 重新 ad-hoc 签名并验证。
- 1Password 锁定、变量缺失、项目未批准或工具缺失时不回退钥匙串；App 可打开并显示解锁重开提示。1Password 条目和 Environment 不变。
- 分发打包明确拒绝本机专用包，避免用户收到依赖个人目录的安装包。

## 验证

- （已由 DevelopmentEnvironmentTests 取代）`python3 scripts/test-development-launcher.py`：真实启动器配模拟 direnv/运行体，验证正常加载、锁定/未批准、缺 key、缺工具；路径/参数含空格，旧 key 不沿用，无凭据 stdout/stderr。
- `swift test`：全量通过；既有 opt-in 跳过独立计数。`bash scripts/build-development-app.sh` 与严格签名检查通过。
- 从未携带 XAI_API_KEY/开发标志的 LaunchServices `open -n` 启动本机包，Helix/Eve 均真实播放完成，actualProvider=grok、音色一致。见[本轮证据](evidence/grok-direct-launch-2026-10-13.json)，包含启动器和原生运行体各自 SHA256。
- 已验证分发脚本拒绝该本机包。人耳听感不由程序结果代替。

## 本机交付与复核

- 固定 head `b1735e0` 双轴复核：Standards 0 项、Spec 0 项发现。
- 全量测试 146 XCTest（8 项既有 opt-in 跳过）、46 Swift Testing，0 失败。真实锁定流程未复验；失败路径为模拟覆盖，现有 FIFO 加载器默认 10 秒超时。
- 安装到 `~/Applications/Sonori.app`，旧 App 与外部 `.command` 已移入 `~/Applications/.Sonori-backups/20261013-000332/`。安装包与受验包的启动器/原生体哈希一致。
- 通过普通系统 App 打开操作启动已安装版本，无外部脚本和预注入变量；设置页显示“由 1Password 提供 Key”，连接测试返回“连接成功，已收到音频。”。现有阵容与历史正常恢复；不改变已配置的声音选择。
