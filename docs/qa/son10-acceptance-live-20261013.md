# SON-10 本机验收（2026-10-13）

**真实验收部分通过，#9 保持开放。** 通过 computer use 操作本机 Sonori 和系统设置，留存截图。续接后八家声音服务连接成功，首轮 dist 声音设置阻塞未再出现；Codex/Cursor 来源错误仍保留。没有修复这些非服务商功能问题。完整 VoiceOver、人耳听感、全部来源新回报、完整摘要质量及胶囊跨 Space 仍未通过。

## 续接状态（用户完成 Touch ID 后）

- OpenAI、MiMo、普通构建的 Grok 及 Gemini 摘要已通过 App 安全字段保存；本轮普通 dist 八个声音服务商的连接测试全部通过，见 [总览](son10-live-evidence-20261013/all-providers-normal-connected.png)。当前 dist 与安装包签名匹配后声音设置可打开；首轮阻塞作为历史观察保留，不扩展成通用根因结论。
- Grok/OpenAI 专用 ASR、Gemini 音频理解转写均 HTTP 200 且匹配固定日语样句；MiMo 中文 ASR HTTP 402，仍未通过。摘要中文事实保留良好，日语“真实来源”被收窄为“音源”，保留质量风险。[服务商报告](providers-live-20261013.md)
- 正常 App 已依次触发亚里士多德 Ara 与图灵 Aoede 的日语试听，第二段结束后未见新增错误；人耳确认通过异步问题等待用户回答，未勾选通过。[Ara](son10-live-evidence-20261013/ara-listening-resumed.png)、[Aoede](son10-live-evidence-20261013/aoede-listening-resumed.png)
- 准备重新播 SunHi 时，computer use 返回「The Mac is locked and automatic unlock could not unlock it」。没有开始本轮韩语重播，也没有改图灵的 Aoede 绑定；已要求用户手动解锁。完整 VoiceOver、全程键盘及胶囊跨 Space 仍保留未通过。
- 本节更新以下首轮矩阵中的 OpenAI/MiMo 配置、ASR、摘要连接和 dist 阻塞现状；首轮操作与未验边界保留，不把新服务商成功填成整个 SON-10 通过。没有改来源或其它功能代码，没有恢复十条积压队列。

续接受验源码为 `a4cd074185cede901475e031599fd3803cbcaa4f`，App 为当前工作区 `dist/Sonori.app`；签名后二进制摘要、配置和 API 结果见 [resumed-validation.json](son10-live-evidence-20261013/resumed-validation.json)。续接没有修改功能源码。

## 用户要求重播

Mac 已解锁，按用户“再来一次”依次重播亚里士多德 Ara 与图灵 Aoede；两段均实际点击 App 试听并观察到停止按钮，第一段结束后才播放第二段。没有更改音色绑定，队列保持暂停十条；用户确认“听到了，不过是一段中文一段日文”；因此只确认两段有声，不确认双日语或接受专属声音。先前将两段都标为日语不准确，以本条用户观察纠正。[Ara 重播](son10-live-evidence-20261013/ara-replay.png)、[Aoede 重播](son10-live-evidence-20261013/aoede-replay.png)。代码线索：`PlaybackController.preview` 按绑定 language 选样句；`LineupVoiceDrawer` 动态 Grok 目录使用 `zh-CN`。这与语言差异相符，但没有读取真实持久数据核定绑定；API 日语成功不代替 App 日语试听。只记录，不改功能代码。此项只更新锁屏现状和试听证据，不代表剩余 GUI 流程完成。

## 首轮受验身份

- macOS 27.0.1 (26A434)，arm64；源代码基线 `582cbe63c23910e679502fc036c3deb740c30b7c`，分支 `codex/son10-live-qa-20261013`，包含本轮 MiMo 增量。
- `/Applications/Sonori.app` 不存在。开工时正在运行的是 `/Users/xianweizhang/Applications/Sonori.app`，PID 63667；主要真实界面、辅助功能、Edge/Grok/韩语交互在这份已运行 App 上检查，**不推断它与源码基线为同一提交**。
- 随后退出旧 App，启动按用户备用路径新构建的 `dist/Sonori.app`。普通实例 PID 10858/14901 可打开真实阵容，但声音设置阻塞。最初打包为 ad hoc，随后只给当前 dist 使用本机现有 Developer ID 签名（与原 App 同一 team）重试，仍阻塞。没有替换 Applications 内的 App，没有做公证或发布。
- 隔离实例 PID 18752 使用 `--ui-smoke-test --lineup-preview`，只验证本轮构建的原生检查和 MiMo 入口；不把隔离数据算真实来源。
- 两份二进制 SHA-256、测试结果与 PID 见 [validation.json](son10-live-evidence-20261013/validation.json)。截图目录为 `docs/qa/son10-live-evidence-20261013/`；每个链接均为本轮证据。

## 首轮逐项结果（续接变化见上节）

| 验收项 | 状态 | 实测现象与截图 |
|---|---|---|
| 打开阵容／设置／菜单栏常驻 | 部分通过 | ⌘L、⌘, 打开真实窗口，关窗/菜单栏注册在本轮隔离检查通过；未取得真实状态项点击的独立截图。[真实阵容](son10-live-evidence-20261013/lineup.png)、[原生检查](son10-live-evidence-20261013/native-smoke.json) |
| VoiceOver 全程：平台、说话者、我的分组与朗读标签 | 部分，未通过完整标准 | 尝试 ⌘F5 后系统开关仍为 off；随后在系统设置开启并回读 on，发送 VO→ 导航。AX 可读「筛选 Grok Bot」「检查 亚里士多德」「当前音色」「提示规则」「朗读方式」；没有读屏音频或可核验的 VO 光标推进证据，也未走完我的分组流程。[系统开启](son10-live-evidence-20261013/voiceover-setting.png)、[窗口](son10-live-evidence-20261013/voiceover-on.png) |
| 深色模式 | 可见区域通过 | 从系统 Light 切 Dark，检查平台侧栏、说话者列表、检查器：未见黑底黑字；历史筛选也可辨。未测全部滚动内容的量化对比度。[深色](son10-live-evidence-20261013/dark.png)、[历史最小样例](son10-live-evidence-20261013/contrast-history.png) |
| 真实多平台阵容 | 显示通过，来源健康失败 | Grok Bot、Codex、Cursor、Antigravity、Yobiru 都实际显示；侧栏数量随自然接收变化。Codex 始终「出错」，Cursor 从「已连接」变为「出错」，底部显示来源暂不可用/无权限/身份变化的通用提示。[阵容](son10-live-evidence-20261013/lineup.png)、[Cursor](son10-live-evidence-20261013/cursor-motion.png)、[后续错误](son10-live-evidence-20261013/keyboard.png) |
| 自动接收真实新回报 | 部分通过 | 观察到本轮会话自动列为「新」，Grok 图灵的自然新回报及 Codex「回复一个字：好」进入历史，队列保持暂停。AG 有真实已有 Review Result 回报，Cursor 有真实项目行，Yobiru 有已有说话者；没有各来源受控新回报闭环、原生 ID/去重核对及 Cursor 新终态证据。[最小 Codex 历史](son10-live-evidence-20261013/contrast-history.png) |
| 系统字号调大与点击区域 | 部分，字号适配未通过 | Preferred reading size 从 Default（slider=4）改成 15pt（slider=7），阵容仍可选择、窗口无明显截断。系统支持应用清单不含 Sonori，未观察到 Sonori 字号放大，不能认定大字号适配完成；未量测所有操作区。[设置](son10-live-evidence-20261013/large-text-setting.png)、[布局](son10-live-evidence-20261013/large-text.png) |
| 完整键盘访问 | 部分，未走完纯键盘主流程 | 系统 Full Keyboard Access 从 off 改 on，执行 ⌘L、Tab×3、⌘,，窗口与焦点入口可用；平台、检查器、连接及历史仍有鼠标操作，不能算全程纯键盘通过。[设置](son10-live-evidence-20261013/keyboard-setting.png)、[阵容](son10-live-evidence-20261013/keyboard.png) |
| 增强对比度 | 走过主要入口，未覆盖全流程 | 从 off 改 on，检查 Grok 列表、检查器与历史入口，未见不可读文本；随后恢复 off。历史最小样例截图是在恢复后保存，不作为增强对比度启用证据。[启用时阵容](son10-live-evidence-20261013/contrast.png) |
| 减弱动态效果 | 走过主要入口，未覆盖全流程 | Reduce motion 从 off 改 on，关闭检查器、切 Cursor 平台、进入设置；界面可操作。未录屏测量动画是否全部关闭，随后恢复 off。[系统设置](son10-live-evidence-20261013/motion-setting.png)、[Cursor](son10-live-evidence-20261013/cursor-motion.png) |
| Grok 试听 | 真实 UI/服务通过，听感未确认 | 亚里士多德 Ara 点击试听后出现「停止声音试听」，设置状态变为「Grok 已连接」；另有本轮生产合成器日语可解码音频。[试听](son10-live-evidence-20261013/grok-preview.png)、[服务结果](providers-live-20261013.md) |
| 韩语试听 | UI 进入播放状态，听感未确认 | 临时选 SunHi 并点「试听当前声音」，出现停止按钮，之后恢复日语 Ara。没有录制实际输出或人耳确认，不勾韩语听感。[韩语](son10-live-evidence-20261013/korean-preview.png)、[恢复](son10-live-evidence-20261013/ara-restored.png) |
| 真实模型摘要质量 | 未验证／认证阻塞 | 界面摘要服务「未连接」；未发送真实回报，后续配置受 1Password Touch ID 阻塞。未评价忠实度、译文或音质 |
| Edge 首次确认 | 通过 | 显示具体发送披露；取消后返回「已取消发送朗读文本」，再次允许后「连接成功，已收到音频」。[首次确认](son10-live-evidence-20261013/edge-consent.png)、[成功](son10-live-evidence-20261013/edge-connected.png) |
| 胶囊关闭与切换 Space | 未完成真实场景 | 本轮自然回报未取得可操作的胶囊；没有实际切换 Space 并核对胶囊。隔离检查只证明不抢焦点、勿扰隐藏等边界，不代替这两项 |
| 重启、断网、离线补收不误播 | 仅重启暂停及隔离补收已观察 | 普通 dist 重开时队列仍「已暂停 · 10」；新隔离实例有「离线补收 1 条，未自动朗读」。未物理断网、未比较真实入箱 ID/队列快照，所以完整标准仍未通过 |
| 首次安装／登录项／注销／升级／卸载／Intel | 本轮未做 | 未创建新 macOS 账号、未切换登录项、未注销、未替换用户安装包；沿用原 SON-10 矩阵的未验边界，不用历史结果填本轮通过 |
| 商标与公开分发另行决定 | 通过范围约束 | 本轮未公开发布；本地签名用于重试启动，不代表公证/Gatekeeper 发行验收 |

## 发现与接续

1. **来源错误：** Codex/后续 Cursor 显示出错。仅能确认界面状态与通用错误提示，不能据此断言具体文件权限或身份是根因；不在此 PR 改来源代码。
2. **声音设置阻塞：** 新 dist 普通进程主线程停在 `VoiceServices.refresh → KeychainVoiceCredentials.read → SecItemCopyMatching`，computer use 超时；同 team 本地签名重试也未解决。[采样栈](son10-live-evidence-20261013/keychain-stack.txt)。未改钥匙串 ACL、未索要或输入用户密码。
3. **系统大字号未明显作用于 Sonori：** OS 支持清单不含该 App，本轮仅确认布局在这项设置下仍可操作；产品字号适配需另作判断。
4. **人工确认缺口：** VO 全程/分组、人耳日语与韩语、跨 Space 胶囊、摘要质量、全来源新终态及断网恢复仍需补实测。没有把“点击过”、AX 标签、API 返回或自动化检查当作听感通过。

服务商补验：原 App 的 Gemini、MiniMax、豆包、千问和 Grok 连接测试均通过；千问「龙安风悦 3.1」日语试听完成，随后恢复 Ara。详见 [服务商报告](providers-live-20261013.md)。

隔离进程已退出，原安装包重新打开为 PID 28872；阵容与声音设置可见，队列仍暂停。新 dist 普通启动的设置阻塞仍保持记录。

本轮对系统外观、VoiceOver、Full Keyboard Access、Increase contrast、Reduce motion、Preferred reading size 的临时改动均恢复原值；日语 Ara 恢复。Edge 发送同意保留为本轮服务商配置。原队列保持暂停，没有恢复播放十条积压。

## 工程验证

`swift build`、`swift test`、`bash scripts/build-app.sh`、`bash scripts/check-design.sh` 通过。170 XCTest，8 个既有 opt-in 跳过，0 失败；48 Swift Testing，0 失败。新增 MiMo 请求/响应和目录边界测试；一处旧测试固定七家供应商，增加第八家后同步更新。

PID 18752 的原生隔离检查 47 passed / 0 failed / 0 skipped：[完整 JSON](son10-live-evidence-20261013/native-smoke.json)。这些结果对应本轮 dist，不能覆盖上方普通启动与真实来源失败。
