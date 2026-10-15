# 历史详情 A 阅读布局 + C 原文对照

日期：2026-10-16。基线：`9bb5c64`；分支：`codex/history-detail-ac`。
来源：用户明确要求实现 A+C、验证后开 PR，不合并、不安装；无独立 issue，不关闭 #9。

## 改动与边界

新增 `ReportDetailView`：摘要或全文译文优先，原文和处理记录默认折叠；无有效生成内容时直接显示原文。错误与最近实际声音保持可见。
对照开关扩大历史弹出层，足够宽时并排，否则上下排列。切换回报或关闭弹出层重置对照；生成内容变为不存在时也重置。
`markRead`、`enqueue`、声音设置沿用原闭包；列表、筛选、最近 50 条及批量已读未修改。Core、Audio、播放协调、接收与存储实现无差异。
隔离 fixture 新增摘要、空白摘要失败、全文译文三个样例；截图 helper 只在双隔离参数与三个 fixture ID 同时匹配时工作。

## 构建与回归

- `swift build`：通过。
- `swift test`：共 388 项，378 通过、10 跳过、0 失败。Core XCTest 179（跳过 4）；App XCTest 151（跳过 6）；Audio Swift Testing 55；Korean Swift Testing 3。
- 跳过项是已有 opt-in 的真实来源、接收回执或音频验收；详情见 `verification-summary.txt`。
- `bash scripts/build-app.sh`：构建并 ad-hoc 签名成功；`codesign --verify --deep --strict dist/Sonori.app` 通过。打包阶段 `lsregister -u` 返回 -10814，未把该步骤记为通过；退出隔离实例后独立核对注册残留，结果见 `cleanup.json`。
- 回退测试：没有新增先失败测试。本轮是展示改造，不是复现业务缺陷；使用既有全套回归及本轮原生交互验证。不以旧验收替代本次运行。

## 本机原生交互

以 `python3 scripts/app-lifecycle.py run --preview lineup` 启动隔离实例；内存凭据、合成回报、临时收件箱，不读取真实来源。

最终 PID 15897，`native-smoke.json` 为 47 通过、0 失败、1 跳过。`searchShortcutFocusesText` 因宿主未授予前台或 keyWindow 跳过，未验证焦点行为。初轮 PID 54312 的 48/48 另存 `native-smoke-initial.json`，不替代最终结果。

| 实操 | 结果与证据 |
|---|---|
| 默认阅读摘要 | 摘要优先，原文与处理记录折叠；`reading-ax.txt`、`summary-reading.png` |
| 打开原文对照 | 生成内容和完整原文并排，顶部操作可见；`comparison-ax.txt`、`summary-comparison.png` |
| 展开原文和处理记录 | 初轮 `expanded-ax.txt`；最终也操作处理记录 |
| 全文译文及对照 | 正确显示全文译文及原文；`translation-ax.txt`、`translation-comparison-ax.txt`、`translation-comparison.png` |
| 失败与空白摘要 | 原文直接显示，文本和播放失败均可见，无对照开关；`failure-ax.txt`、`failure-reading.png` |
| 阅读、切换、展开 | 收件箱前后 SHA256 相同，见 `viewing-state.json` |
| 标为已读 | 未读 18→17，未播状态保持；`mark-read-ax.txt` |
| 在对照中重播 | 保持已读，变为排队，暂停队列 0→1；摘要和对照仍保留，符合 enqueue 原行为；`replay-ax.txt` |

PNG 为本进程原生 popover 内容 bitmap，透明材质区域不是深色模式证据。`comparison.png` 为初轮父窗口截图，存在 popover 边界裁切，仅保留过程记录。

![阅读布局](summary-reading.png)

![原文对照](summary-comparison.png)

## 没跑到的项目

未在真实来源、真实服务或实际音频环境验证；未安装、未合并。
未实测小屏上下布局、多显示器定位、VoiceOver 完整流程、深色与高对比、长篇压力、prepared 清除生成内容时退出对照的动态分支。
窗口焦点检查最终跳过；不把 AX 标签存在当作完整无障碍验收。
最终源码及打包二进制哈希见 `artifact-sha256.txt`。隔离实例已退出，包与临时收件箱清理结果见 `cleanup.json`。
