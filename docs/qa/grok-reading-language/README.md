# Grok 日文朗读语言修复验收 — 2026-10-15

用户要求保留亚里士多德的日文与 Grok Ara，修复兼容判断、试听和实际播报；只开 PR，不安装、不改真实配置或数据。

## 根因与取舍

动态目录把所有 Grok 音色绑定为 zh-CN，兼容检查按该标记拒绝日文；试听和合成又沿用该标记。官方说明内置音色与语言独立，支持 ja：https://docs.x.ai/developers/model-capabilities/audio/text-to-speech 。

兼容判断仅对 Grok 的多语言能力放行。VoiceProfile.forReading 在运行时值副本上解析显式中／日／英／韩目标；调用点覆盖 pump、begin（含已准备文本）和试听。保留旧绑定、不迁移数据，不更换 Ara，不改变 original／voice 既有含义；其他供应商仍按原兼容规则检查。目录新增条目的标记取当前朗读目标或既有语言，不再固定中文。已入队任务使用自己的 reading 快照。

## 回退测试

- 新增 testGrokAraJapanesePreviewAndPlaybackIgnoreLegacyChineseCatalog：修前实际执行得到 14 个断言失败（中文试听、正式播放被拦、没有实际音色）；修后四个场景通过。覆盖即时摘要、已准备文本、试听、Grok/Ara/日文配置及说话者持久设置不变。播放场景在入队后把 fixture 说话者改为英文，仍应按冻结的日文任务执行。
- 新增 testGrokAssignmentAndPresetPreserveJapaneseReading：手选和批量选择接受多语言 Ara，保留日文；系统／Edge 中文音色仍拒绝；原语言与跟随音色不重新解释，重开 fixture 仍保留旧绑定。
- 新增 testGrokJapaneseRejectsChinesePreparedTextBeforeSynthesis：中文误译不能进入日文 Grok 合成。
- ProviderWireTests.requestsAndVoices 捕获真实合成器的模拟 HTTP 请求，断言 voice_id=ara、language=ja、日文文本；不访问网络。

## 本轮验证

- swift test 全量：零失败；真实来源、真实音频等 opt-in 项保持跳过。随后新增 wire/误译检查，ProviderWireTests 4 项通过，CloudPlaybackTests 25 项及 LineupTests 通过。
- bash scripts/build-app.sh：构建、签名成功。未注册 dist 包注销返回 -10814，旧构建收尾脚本输出警告；没有安装。初次 smoke 早于打包完成而拒绝不存在的 App，打包完成后重新运行成功。
- python3 scripts/app-lifecycle.py run --preview smoke：独立 Sonori QA，PID 40766，46/46 passed，无 skipped。证据见 [报告](smoke-40766.json)。验证完成后仅终止该 QA PID，由生命周期入口清理临时包。
- git diff --check：通过。

## 真实使用与未覆盖

此前在日常 App 界面复现了 Ara／日文的兼容警告；本补丁未安装到日常 App。此次在真机运行了隔离原生 shell 检查，使用临时数据和内存凭据；没有对修复后的 Ara 发真实 API 请求，没有进行日文人耳听感验收，也未直接在隔离界面人工检查该特定组合。旧版 Codex/Eve 中文听感通过不能替代本补丁日文验收。未在真实环境验证修复后的日文播报。

## PR #108 审阅补验

- 用户本轮明确授权审阅、修复后合并，不安装或改动生产配置数据。
- 固定审阅基线 7de769d，集成主线后的代码 b96eb5b；与主线冲突仅为 LESSONS/DECISIONS 末尾追加段落，保留双方内容。
- 规范与需求两条独立审阅均无阻塞项；不为两个警告表达式的非阻塞重复计算扩大改动。
- 回退测试：原 Ara 回归的先失败证据继续有效，本轮无新增行为修正；对集成后的代码重新运行全量 swift test，350 项中 342 通过、8 项 opt-in 跳过、0 失败（Core XCTest 158、App XCTest 134、Swift Testing 58）。
- 真实使用情况：重新构建打包，在真机独立 QA 原生检查 46/46 通过，无跳过；本轮 PID 68703 与独立 domain 见 [新报告](review-smoke-68703.json)，不复用旧报告。完成后只终止本轮 QA 并通过生命周期入口清理。
- 没跑到的项目：未在真实环境验证修复后的 Grok 日文 API 与听感；真实来源/可听音频 opt-in 项跳过，未安装到日常位置，未读取或写入用户配置和数据。构建的未注册 dist 注销仍出现 -10814 警告，隔离会话的注册/清理由生命周期入口完成。
