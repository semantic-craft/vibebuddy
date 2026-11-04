# Cindy 本机最终回复播报

Cindy 的出口 hook 经随包 Node worker 向 Sonori 发送最终回复，再复用现有收件箱、摘要、说话者设置和播放队列。来源默认关闭，只使用一个 Cindy 平台说话者。接收端与 0.1.0 插件已随 Sonori 0.13.0 分发；插件已在本机 Cindy 0.1.124 安装启用，真实 Codex 回报与 Gemini 播放完成已验证。其他引擎和取消／失败路径未覆盖。

## 接入契约

`plugins/cindy/ghost.json` 声明 v3 清单、常驻入口、`will-assistant-message` hook 和按需 Node worker，最低 Cindy 版本为 0.1.124。普通插件网络接口不支持本机 HTTP，因此使用 Cindy 自带的 Node 运行时，无需额外安装 Node。

`main.js` 只处理该出口事件，不修改回复。最多四个在途调用，RPC 超时 2.5 秒，外层等待上限 3 秒；每个分支最终返回 `allow`。`node/worker.cjs` 是宿主加载后即启动的 stdio 入口，`node/delivery.cjs` 承担可独立验证的投递。worker 只接受 `sonori/report`，读取 Sonori 自己的 `~/Library/Application Support/Sonori/hook-token`，拒绝符号链接及非法令牌，向固定的 `http://127.0.0.1:9876/hook?agent=cindy` 发送一次带鉴权的 POST。总超时 2 秒，不跟随重定向，不重试，不保存正文或令牌。

请求形状：

```json
{"version":1,"session_id":"synthetic-session","delivery_id":"hook-id","text":"最终回复","timestamp":"2026-11-04T00:00:00.000Z"}
```

- `session_id` 来自 Cindy 的 `sessionId`，最多 512 UTF-8 字节；`delivery_id` 来自 `hookId`，最多 1024 字节。
- 正文非空且不超过 256 KiB；整个 RPC 参数还必须不超过 256 KiB，因此可用正文略小。不截断文本。
- `CindyHook` 映射为 `HookCompletion`，来源固定 `cindy`、原生编号为 `delivery:<hookId>`，后续开关、身份、去重、入箱和播放均由既有代码负责。
- HTTP 201 表示入箱、200 表示已收过；关闭来源时拒收。不把 HTTP 成功当作已播放。
- 启用但未收到回报时显示“等待 Cindy 回报”，不推断插件安装状态，不调用 Hook 文件安装器。

## 兼容边界

实现核对基线为 Cindy 0.1.124 的提交 [`a5bd13c`](https://github.com/makecindy/cindy/tree/a5bd13c69b9f984ebee5fe32c737e489b6ab47dc)。其 [完成事件处理](https://github.com/makecindy/cindy/blob/a5bd13c69b9f984ebee5fe32c737e489b6ab47dc/apps/desktop/src/main/maker-ipc/sessionEventTerminal.ts) 与 [出口筛选](https://github.com/makecindy/cindy/blob/a5bd13c69b9f984ebee5fe32c737e489b6ab47dc/apps/desktop/src/main/cindy-brain/assistantReplyHook.ts) 决定事件是否发给插件；Sonori 不自行解析流式、思考、工具事件或会话数据库。

[插件网关](https://github.com/makecindy/cindy/blob/a5bd13c69b9f984ebee5fe32c737e489b6ab47dc/apps/desktop/src/main/cindy-brain/subscriptionGateway.ts) 为一次 hook 调用生成随机 ID，并未暴露持久回合 ID。因此去重只覆盖 Sonori 本进程内相同投递 ID；宿主重建 ID、Sonori 重启、账号切换的身份边界以及其他引擎来源同时上报，均不保证去重。多个出口插件按序处理，本插件所见文本可能被后续插件修改。自动续跑、伙伴或后台任务不在首版覆盖承诺内。

Sonori 未运行、来源关闭、超时或容量已满时允许漏报；恢复后不补历史。关闭 Sonori Cindy 来源停止入箱；在 Cindy 停用插件停止发送。停用不删除会话或轮换共享令牌。

## 自验证

在仓库根目录、非 login shell 中运行：

```sh
scripts/check
bash scripts/build-app.sh
python3 scripts/verify-cindy.py --app dist/Sonori.app
```

`check` 包含 Swift 接收与身份行为、Node 插件行为和生命周期脚本回归。共享合成 fixture 位于 `Tests/SonoriCoreTests/Fixtures/cindy/`。插件测试使用真实临时 HTTP socket，Cindy API 使用替身；测试配置仅经本地模块调用注入，RPC 不能修改目标地址或令牌路径。

`verify-cindy.py` 通过统一生命周期入口顺序运行两个有限 QA 场景：默认关闭拒收，以及启用后真实 worker 投递到真实 Sonori HTTP 接收器、相同 ID 去重、同文不同 ID 分别入箱并静默播放。它核对本轮 PID、关闭真实来源监听、使用临时令牌和合成模型／音频，退出时关闭 QA 并释放端口、删除临时数据。无需另跑它已覆盖的步骤。

这些检查证明本机接入与既有播放链路，不证明 Cindy 宿主已装载插件、真实服务合成或人耳听感。实际执行结果记在交付 PR，不存验收日志到仓库。

## 插件交付

导入说明见 [INSTALL](../INSTALL.md)，当前边界见 [HANDOFF](../HANDOFF.md)。使用目标 Cindy 的官方 `ghost_forge_pack` 校验并生成插件包；单独通过 manifest 校验不等于完成打包。本机可在 Cindy 的项目会话中调用 `mcp__cindy__ghost_forge_pack`，传入作者源码目录的绝对路径。工具将包生成到源码目录，再原样移到 `dist/cindy/`；不手工压缩代替官方校验。

本机 Cindy 0.1.124 的 Codex 引擎短任务已确认：最终回复经插件进入日常 Sonori，界面显示收到 1 条回报，同一回报的 Gemini 播放已完成；本次观察窗口未见其他来源回报。此证据仅覆盖该引擎正常结束；其他引擎、取消／失败、worker 故障的真实宿主行为及人耳听感仍未覆盖，不保证所有配置均无双播。后续只补实际需要的缺口，不重复已有离线回归。架构约束统一维护在 [DECISIONS](../DECISIONS.md)。
