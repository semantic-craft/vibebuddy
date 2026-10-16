# M1 编码器 fixture

`inbox-v1-m1.json` 由 M1 合并提交 `65fddc535c7c245e55034575636dd73e367e4b6c` 的原始 `Models.swift` 和 `ReadingSettings.swift` 编译生成，使用原 M1 模型的 Codable 编码路径和当前宿主的 Foundation `JSONEncoder`，没有用 M2 类型删字段模拟。

所有内容为 stub：两个同名、同原生 ID、不同账号的 bot，一条已读已播放摘要回报，一条带错误的待播回报及准备好的队列任务、来源连接和文本设置。无真实源、Key 或凭据。

重放：在仓库运行 `bash Tests/SonoriCoreTests/Fixtures/generate-m1.sh`；只编译临时生成器并更新 fixture，不安装或启动应用。TextService 与队列的 UUID 由原 M1 初始化器生成，每次重放可能不同。

`inbox-v2-m2.json` 由 M2 合并提交 `bcb67629340337cbd14f1f116017d1189e177ab8` 的原始 Codable 模型生成，包含同名跨账号 bot、系统音色、云端目录绑定、收藏与冻结的待播任务。运行 `bash Tests/SonoriCoreTests/Fixtures/generate-m2.sh` 可重建；不读取用户数据或凭据。

`inbox-v4-137.json`（v4 清单）与 `inbox-v4-137.bodies.json`（正文版本）由 `python3 Tests/SonoriCoreTests/Fixtures/generate-v4-137.py` 生成，供 #137 SQLite 迁移测试使用。全部为合成内容：含正文版本与需求上下文、两条待播（一条已准备、一条与回报正文不同）、置顶说话人 30 天前的历史、断开会话记录、别名、来源开关和连接。测试把两者复制到临时目录，分别命名为 `inbox-v1.json` 与清单指定的 `inbox-v1.json.bodies-<sha256>.json`；不读真实收件箱。
