# 朗读音色目录核查（2026-10-19）

## 摘要

- 对照对象：`Sources/SonoriAudio/VoiceCatalogData.swift` 中的 `.readAloud` 目录，与 8 家服务商的一手文档逐条核对。所有来源的访问日期都是 2026-10-19。
- 无需修改的有 4 家：OpenAI（13 个）、Gemini（30 个）、Grok（28 个）、MiMo（8 个）。它们的音色 ID 与官方完全一致，语言标注也和官方说法相符。
- 最大缺口是韩语：Doubao、MiniMax、Qwen 官方都有能说韩语的音色，但仓库在 `ko` 下一个也没有。三家目录都不超过 15 个，所以 `shortlist` 会因“匹配为空”回退到整个列表，把中文或日文音色当作韩语选项展示。
- 语言标注不符：Qwen 3.0 的 9 个中文音色官方标注为“中文（普通话）、英文”，仓库只标了 `.chinese`；Qwen 3.1 的 4 个多语种音色官方支持韩语，仓库只标了 `.japanese`；Doubao 的 `zh_*_uranus_bigtts` 官方写“支持30+语种识别”，覆盖英、日、韩，仓库只补了 `.japanese`。
- 数量缺口：MiniMax 国内版有中文 58 / 英文 16 / 日文 15 / 韩文 49 个，仓库只有 6 / 2 / 6 / 0。Edge 在仓库中只有 12 个，但 Azure 官方的 zh/en-US/ja/ko 标准音色加多语言音色超过 100 个。不过 Sonori 实际走的接口能用哪些音色，官方没有文档，需要先实测。

## 方法与边界

- 只读一手来源：官方文档、官方 API 参考，以及官方文档站的 Markdown 导出（`.md` / `llms.txt`）。火山引擎用的是文档中心的 `getDocDetail` 接口取正文，内容与网页相同。搜索摘要没有作为结论依据。
- 没有使用任何凭据，也没有调用需要密钥的列音色接口（xAI `GET /v1/tts/voices`、MiniMax `get_voice`、Edge `voices/list` 都没有调用）。
- “平台 IP 音色”沿用仓库文件头的口径：火山标注为抖音 / 剪映 / 豆包 / 番茄小说 / 猫箱同款的音色不计为缺漏。
- 仓库计数按 `CatalogVoice.speaks(_:)` 的逻辑：`language == nil` 时四种语言都算，否则算 `language` 加上 `additionalLanguages`。

---

## 1. OpenAI

**来源**
- 指南 https://developers.openai.com/api/docs/guides/text-to-speech ，节「Voice options」「Supported languages」。
- API 参考 https://developers.openai.com/api/reference/resources/audio/subresources/speech/methods/create ，参数 `voice`、`model`。

**官方要点**
- 内置音色共 13 个：`alloy ash ballad coral echo fable nova onyx sage shimmer verse marin cedar`。API 参考的 `voice` 枚举与此一致。官方推荐用 `marin` 或 `cedar` 获得最佳质量。`tts-1` / `tts-1-hd` 只支持其中 9 个，没有 `ballad verse marin cedar`。
- 模型：`tts-1`、`tts-1-hd`、`gpt-4o-mini-tts`、`gpt-4o-mini-tts-2025-12-15`。
- 语言：官方说 “Voices are currently optimized for English.” 语言支持跟随 Whisper，列表中有 Chinese、Japanese、Korean。官方没有给单个音色标语言。
- 另外支持自定义音色对象 `{ "id": "voice_…" }`。
- 指南开头写的是 “11 built-in voices”，但「Voice options」一节写 13 个，官方自身前后不一致。

**对照**

| 项 | 结论 |
|---|---|
| ① 官方有、仓库缺 | 无 |
| ② 仓库有、官方查不到 | 无 |
| ③ 语言标注 | 一致。仓库全部为 `nil`（多语言），与官方“不按音色区分语言”相符；只是官方说明了对英文做过优化 |
| ④ 四语之外 | 跟随 Whisper 的 57 种语言 |

## 2. Google Gemini TTS

**来源**：https://ai.google.dev/gemini-api/docs/speech-generation ，节「Voice options」「Supported languages」。

**官方要点**
- 30 个预置音色：Zephyr、Puck、Charon、Kore、Fenrir、Leda、Orus、Aoede、Callirrhoe、Autonoe、Enceladus、Iapetus、Umbriel、Algieba、Despina、Erinome、Algenib、Rasalgethi、Laomedeia、Achernar、Alnilam、Schedar、Gacrux、Pulcherrima、Achird、Zubenelgenubi、Vindemiatrix、Sadachbia、Sadaltager、Sulafat。
- 模型：`gemini-3.8-flash-tts`、`gemini-3.8-flash-lite-tts`（仓库默认）、`gemini-3.1-flash-tts-preview`、`gemini-2.5-pro-preview-tts`。
- 语言：模型会自动检测输入语言，音色不绑定语言。3.8 Flash 支持 130 多种语言，Flash-Lite 支持 100 多种。Chinese (Hans/Hant)、Japanese、Korean、English 都没有“仅 Flash”标记，也就是 Flash-Lite 同样支持这四种。
- 另有 Extended Voice Library（`GET /v1beta/voices`，可按 `language_code` 筛选）。它与账号相关，仓库有意不收录（见 `docs/VOICE-CATALOG.md`）。

**对照**

| 项 | 结论 |
|---|---|
| ① 官方有、仓库缺 | 无（30/30） |
| ② 仓库有、官方查不到 | 无 |
| ③ 语言标注 | 一致，全部为 `nil` |
| ④ 四语之外 | 约 100–130 种，含粤语 |

## 3. xAI Grok TTS

**来源**
- 指南 https://docs.x.ai/developers/model-capabilities/audio/text-to-speech ，节「Voices」「Supported Languages」。音色表由组件渲染，本次从页面数据中提取。
- API 参考 https://docs.x.ai/developers/rest-api-reference/inference/voice ，节「GET /v1/tts/voices」。

**官方要点**
- 指南的音色表共 28 行：carina zagan helix orion luna iris altair zenith perseus helios lux kepler rigel cosmo celeste ursa sirius lumen castor naksh atlas aurora liora ara eve leo rex sal。默认音色为 `eve`，ID 不区分大小写。
- 语言：指南说所有音色都能说全部支持的语言（“All voices can speak every supported language”）。共 20 种语言加 `auto`，含 `zh`、`ja`、`ko`、`en`。
- `GET /v1/tts/voices` 的响应字段为 `voice_id`、`name`、`language (string | null)`。官方响应示例里每个音色都写 `"language": "en"`，示例只列了 26 个（没有 aurora、liora）。这与指南“任意音色说任意语言”的说法矛盾。

**对照**

| 项 | 结论 |
|---|---|
| ① 官方有、仓库缺 | 无（28/28） |
| ② 仓库有、官方查不到 | 无 |
| ③ 语言标注 | 一致，全部为 `nil`。动态拉取（`LineupVoiceDrawer.swift` 第 155 行起）忽略了接口返回的 `language` 字段，统一当作多语言处理。按指南这是正确的；如果以后改为读取该字段，所有音色都会被误标为 `en` |
| ④ 四语之外 | ar、bn、de、es、fr、hi、id、it、pt、ru、tr、vi 等 16 种 |

## 4. 火山引擎 豆包语音合成大模型 2.0（`seed-tts-2.0`）

**来源**
- https://www.volcengine.com/docs/6561/1257544 「音色列表」，文档更新时间 2026-10-13T08:17Z。
  - 表一：「"豆包语音合成模型2.0、S2S-O2.0、S2S-全双工" 音色列表」及表前的“注”。
  - 表二：「"豆包语音合成模型2.0" 外语音色列表」。

**官方要点**
- 表一共 294 个，全部是 `uranus` 音色，其中 112 个带“同款”IP 标签：
  - `zh_*_uranus_bigtts` 共 90 个，非 IP 54 个。语种列为“中文、支持30+语种识别”，其中 Vivi 2.0 还单独写了日文、印尼语、墨西哥西语。
  - `ICL_uranus_zh_*_tob` 共 186 个，非 IP 115 个。语种列只写“中文”，没有 30+ 语种识别。
  - 英文 18 个：3 个 `*_bigtts` 加 15 个 `ICL_uranus_en_*`。
- 表一注 2：中文音色也有英文能力，但英文场景更推荐用英文音色。
- 表一注 3：30 个语种的自动识别覆盖中、英、日、韩、俄等，只适用于单向流和双向流接口。注中原文：“若两个参数均未指定则默认走原有中英链路”，也就是说要读韩语，必须传 `explicitlanguage` 或打开自动语种识别。
- 表二共 156 个，全部是 `uranus`，没有 IP 标签：英语 52、日语 9、韩语 4、印尼语 16、巴西葡语 13 等。个别音色注明“仅限单向流”。Sonori 使用的 `/api/v3/tts/unidirectional` 正是单向流，不受影响。
  - 日语 9 个：`ja_male_yusuke`、`ja_female_bv024`、`ja_female_bv520`、`ja_female_bv521`、`ja_female_bv522`、`ja_female_bv523`、`ja_male_bv524`、`ja_female_minimi`、`ja_female_shirou`（均带 `_uranus_bigtts` 后缀）。
  - 韩语 4 个：`ko_male_bv545`、`ko_female_bv546`、`ko_male_m03`、`ko_male_shane`（同上）。

**对照**（仓库 `.readAloud` 共 27 个：20 个中文附加日语，7 个英文）

| 项 | 结论 |
|---|---|
| ① 官方有、仓库缺 | **日语专属 9 个、韩语专属 4 个全部缺失**。非 IP 的 `zh_*_bigtts` 缺 34 个，例如少年梓辛、温柔妈妈、解说小明、深夜播客、渊博小叔、阳光青年、少儿故事。非 IP 的 `ICL_uranus_zh_*` 115 个一个也没收；它们只说中文，按需挑选即可。英文缺 63 个，其中不少以真人或影视角色命名，如 `en_male_brad_pitt_p1`、`en_male_tom_hiddleston_p1`、`en_female_zendaya_p1`、`en_female_lana_del_rey_*`、`en_male_gollum`、`ICL_uranus_en_male_the_grinch_tob`、`…_kevin_mccallister_tob`。这些没有“同款”标签，但授权风险与 IP 音色相同，建议按同一口径不收 |
| ② 仓库有、官方查不到 | 无，27 个都在表一中 |
| ③ 语言标注 | 20 个 `zh_*_bigtts` 仓库标为 `.chinese` 附加 `[.japanese]`，但官方“30+语种识别”还包括韩语和英语：应补 `.korean`，`.english` 可以补，官方说能用但不推荐。补韩语前，`DoubaoSpeechSynthesizer` 需要在韩语时传 `explicit_language: "ko"`，目前只给日语传。另外 `zh_female_zhixingnv_uranus_bigtts` 官方场景是“通用场景”，仓库放在“风格音色”分类，这是有意的产品分组，不算错误 |
| ④ 四语之外 | 印尼、西班牙（含墨西哥）、巴西葡语、泰、越、俄、法、马来、意、菲、阿、德等，外加 8 种中文方言 |

## 5. 阿里云 千问 Qwen-Audio-TTS（百炼）

**来源**：https://help.aliyun.com/zh/model-studio/qwen-audio-tts-voice-list 「Qwen-Audio-TTS音色列表」，节「系统音色」下的 `qwen-audio-3.1-tts-flash`、`qwen-audio-3.0-tts-plus`、`qwen-audio-3.0-tts-flash`，以及「基础音色」。

**官方要点**
- 页面说明：音色必须属于当前模型，不能混用；文本应使用该音色支持的语言。
- `qwen-audio-3.0-tts-flash`（仓库默认）有 12 个系统音色：
  - 9 个中文音色，语言写“中文（普通话）、英文”：`longanfengyue`、`longanyuanfei`、`longanlingxi`、`longanxiaoxin`、`longanhuan_v3.6`、`longjielidou_v3.6`、`longpaopao_v3.6`、`longhuohuo_v3.6`、`longchuanshu_v3.6`。
  - 3 个英文音色，语言写“英文”：`loongmary`、`loongeva_v3.6`、`loongjohn`。
  - 另有 500 多个声音复刻生成的“基础音色”，只以 Excel 发布，本次未逐条核对。
- `qwen-audio-3.1-tts-flash`（仓库 `styledModel`）有 68 个系统音色：
  - 「多语种与方言音色」4 个：`longanhuan_v3.1`、`longanlingxin_v3.1`、`longanfengyue_v3.1`、`xunanchuan_v3.1`。节首写明四个都支持全部 8 种方言，以及日语、韩语、法语、德语、葡萄牙语、意大利语、越南语、印尼语。普通话和英文在该节没有明确写出，**官方未标注**。
  - 「精品中文音色」22 个，注明仅支持普通话。
  - 「精品英文音色」15 个（`Emily_v3.1`、`Luna_v3.1`、`Eric_v3.1` 等），注明仅支持英文。
  - 「其他系统音色」27 个（`longanyuanfei_v3.1` 等），**语言官方未标注**。

**对照**（仓库 `.readAloud` 共 19 个）

| 项 | 结论 |
|---|---|
| ① 官方有、仓库缺 | 3.0-flash 12 个全部收录。3.1 精品英文 15 个一个没收，而且它们支持新加坡地域；精品中文 22 个只收了 `xiaoxingzhi_v3.1`、`anyuqing_v3.1`、`anruorou_v3.1` 3 个 |
| ② 仓库有、官方查不到 | 无 |
| ③ 语言标注 | **3.0 的 9 个中文音色官方是“中文、英文”，仓库只标 `.chinese`，应补 `additionalLanguages: [.english]`**。**3.1 的 4 个多语种音色仓库标为 `.japanese`，但官方同样支持韩语，应补 `.korean`**；普通话官方没写，`docs/VOICE-CATALOG.md` 记录过 2026-10-13 的日语实测，没有中文实测。另外仓库给 `xiaoxingzhi_v3.1` 起的名字是“严肃播报”，官方名称是萧行之（女）；仓库没填 gender，不算错 |
| ④ 四语之外 | 3.1 多语种：法、德、葡、意、越、印尼，外加 8 种方言 |

## 6. MiniMax T2A 系统音色

**来源**
- 国内版（Sonori 请求 `api.minimax.cn`）：https://platform.minimaxi.com/docs/faq/system-voice-id ，会重定向到 platform.minimax.cn，表「系统音色列表」，列为“序号 | 语言 | 音色 ID | 音色名称”。
- 国际版：https://platform.minimax.io/docs/faq/system-voice-id ，「System Voice ID List」。
- API 参考：https://platform.minimaxi.com/docs/api-reference/speech-t2a-http ，参数 `voice_id`、`language_boost`。

**官方要点**
- 国内版共 327 个：中文（普通话）58、中文（粤语）6、英文 16、日文 15、韩文 49、葡萄牙文 73、西班牙文 47，以及印尼、俄、法等。
- 国际版共 332 个，与国内版差异很大：英文 45 个，其中 40 个 `English_*` 只在国际版；国内独有的中文音色有 30 个，例如 `male-qn-*`、`*-jingpin`、`wumei_yujie`、`diadia_xuemei`。
- 每个音色只标一种语言，官方没有说它们能跨语言。API 参考的 `language_boost` 只用于增强对指定小语种和方言的识别。
- API 参考 `voice_id` 的描述里还举了列表之外的 ID，例如 `Japanese_Whisper_Belle`、`English_Insightful_Speaker`、`English_Persuasive_Man`、`English_Lucky_Robot`、`moss_audio_*`，并说完整列表要调 `get_voice` 接口（需要密钥，本次未调用）。所以**静态列表并不完整**。

**对照**（仓库 14 个：中文 6、英文 2、日文 6）

| 项 | 结论 |
|---|---|
| ① 官方有、仓库缺 | **韩文 49 个全部缺失**，例如 `Korean_SweetGirl`、`Korean_CalmLady`、`Korean_CalmGentleman`、`Korean_IntellectualMan`。日文另缺 9 个（如 `Japanese_GracefulMaiden`、`Japanese_InnocentBoy`、`Japanese_SportyStudent`）。中文另缺 52 个，例如 `Chinese (Mandarin)_Male_Announcer`、`Chinese (Mandarin)_Gentleman`、`Chinese (Mandarin)_Radio_Host`、`male-qn-jingying`。英文另缺 14 个（国内版） |
| ② 仓库有、官方查不到 | 无，14 个都在国内版列表中。注意 `diadia_xuemei`、`wumei_yujie`、`female-*`、`male-qn-qingse`、`English_Trustworthy_Man` 只在国内版；如果以后支持国际端点，这些 ID 可能不可用（官方未说明） |
| ③ 语言标注 | 一致，都是单语言 |
| ④ 四语之外 | 葡、西、印尼、俄、法、意、泰、波兰、罗马尼亚、德、希腊、捷克、芬兰、印地、阿、土、乌、荷、越，外加粤语 |

补充：如果要加韩语音色，按官方 `language_boost` 的用法，最好在韩语时传 `"Korean"`。目前 `MiniMaxSpeechSynthesizer.swift` 第 28 行只给日语传。

## 7. 小米 MiMo TTS

**来源**
- https://mimo.mi.com/docs/en-US/quick-start/usage-guide/audio/speech-synthesis-v2.5 ，节「Speech Synthesis Using Built-in Voices › Built-in Voice List」。
- https://mimo.mi.com/docs/en-US/api/audio/tts ，参数 `voice`。

**官方要点**
- 内置音色只用于 `mimo-v2.5-tts`，共 9 个取值：
  - `mimo_default`：语言随部署集群变化，国内集群为冰糖，其他集群为 Mia。
  - 冰糖、茉莉（Chinese / Female），苏打、白桦（Chinese / Male）。
  - Mia、Chloe（English / Female），Milo、Dean（English / Male）。
- 文档没有提到日语或韩语。方言（东北、四川、河南、粤语）属于风格控制，不是独立音色。

**对照**

| 项 | 结论 |
|---|---|
| ① 官方有、仓库缺 | 只缺 `mimo_default`。它的语言随集群变化，无法标注，不收录是合理的 |
| ② 仓库有、官方查不到 | 无 |
| ③ 语言标注 | 一致 |
| ④ 四语之外 | 无（只有方言风格） |

## 8. 微软 Edge 朗读

**来源**
- 官方音色表：Azure Speech https://learn.microsoft.com/en-us/azure/ai-services/speech-service/language-support?tabs=tts ，节「Text to speech」的完整音色表、「Multilingual voices」及脚注 2。
- 参考实现（只读）：本机 `~/.cache/xerj-ref/sonori/edge-tts`（commit `bd44c1d`，2026-10-14）中的 `src/edge_tts/voices.py`、`constants.py`。它从 Edge 内部的 `…/readaloud/voices/list` 拉取列表，需要动态生成 `Sec-MS-GEC`。**微软没有公开 Edge 朗读的音色清单**，本次也没有调用该接口。

**关键事实**
- Sonori 的 `EdgeTTSSpeechSynthesizer` 实际并不走 Edge 的 readaloud 接口。它通过 `dev.microsofttranslator.com/apps/endpoint` 换取令牌，再调用 `https://{region}.tts.speech.microsoft.com/cognitiveservices/v1`（`EdgeTTSSignature.swift`、`EdgeTTSSpeechSynthesizer.swift` 第 98 行）。这个通道能用哪些 Azure 音色（HD、Turbo、预览音色等），**官方没有文档**。下面的“官方可用”只表示 Azure 文档里存在这些音色，能否在 Sonori 中合成要另外实测。
- Azure 表里的 Standard 音色（每个只说本 locale 的语言）：
  - zh-CN 21 个（Xiaoxiao、Yunxi、Yunjian、Xiaoyi、Yunyang、Xiaochen、Xiaohan 等）。另有 zh-HK 3、zh-TW 3、方言 locale 7、yue-CN 2、wuu-CN 2。
  - en-US 30 个，ja-JP 7 个（Nanami、Keita、Aoi、Daichi、Mayu、Naoki、Shiori），ko-KR 9 个（SunHi、InJoon、BongJin、GookMin、Hyunsu、JiMin、SeoHyeon、SoonBok、YuJin）。
- 多语言：名称含 `MultilingualNeural` / `DragonHDLatestNeural` / `DragonHDOmniLatestNeural` 的音色支持多种语言。脚注 2 说所有多语言音色都能按输入文本自动检测到的语言朗读。`*MultilingualNeural` 共 59 个，其中 zh-CN 8 个（如 `zh-CN-XiaoxiaoMultilingualNeural`）、ja-JP 1 个（Masaru）、ko-KR 1 个（Hyunsu）、en-US 29 个。每个多语言音色具体支持哪些语言，本次没有逐条核对。

**对照**（仓库 12 个：中文 6，含 zh-HK、zh-TW 各 1；英文 2；日文 2；韩文 2）

| 项 | 结论 |
|---|---|
| ① 官方有、仓库缺 | zh-CN Standard 缺 17 个，ja-JP 缺 5 个，ko-KR 缺 7 个，en-US 缺 28 个；`*MultilingualNeural` 一个没收。前提是 Sonori 的通道能用到它们（待实测） |
| ② 仓库有、官方查不到 | 无，12 个都在 Azure 表中 |
| ③ 语言标注 | 单语言标注正确。`zh-HK-HiuGaaiNeural`（粤语）被标为 `.chinese`，用户按“中文”筛选时会选到粤语，建议在名称或分类里写清楚。目前已放在“粤语 (香港)”分类，可以接受 |
| ④ 四语之外 | Azure 共 650 个音色，覆盖 140 多个 locale |

---

## 总表：按“服务商 → 语言”筛选的可用数

“官方”指官方文档中可用于该语言、且不属于平台 IP 的音色数；多语言音色在每种语言下都计入。括号内是仓库当前 `speaks()` 的计数。

| 服务商 | zh | en | ja | ko | 说明 |
|---|---|---|---|---|---|
| OpenAI | 13（13） | 13（13） | 13（13） | 13（13） | 官方称针对英文优化 |
| Gemini | 30（30） | 30（30） | 30（30） | 30（30） | |
| Grok | 28（28） | 28（28） | 28（28） | 28（28） | 另有动态拉取 |
| Doubao 2.0 | 169（20） | 65 专属 + 54 中文跨语（7） | 9 专属 + 54 中文跨语（20） | 4 专属 + 54 中文跨语（**0**） | zh = 54 `bigtts` + 115 `ICL`；跨语需传 `explicit_language` |
| Qwen 3.0 + 3.1 | 31 已标注 + 27 未标注（12） | 18 专属 + 9 中文兼英文（3） | 4（4） | 4（**0**） | 3.1 多语种 4 个的普通话能力官方未标注 |
| MiniMax（国内） | 58（6） | 16（2） | 15（6） | 49（**0**） | 静态列表不完整，以 `get_voice` 为准 |
| MiMo | 4（4） | 4（4） | 0（0） | 0（0） | 官方不支持日语、韩语 |
| Edge（Azure 表） | 21 + 8 多语言 + 港台 6（6） | 30 + 59 多语言（2） | 7 + 59（2） | 9 + 59（2） | Sonori 通道的可用范围官方未文档化 |

Qwen 计数：zh 31 = 3.0 的 9 个 + 3.1 精品中文 22 个；“27 个未标注”指 3.1「其他系统音色」。en 18 = 3.0 英文 3 个 + 3.1 精品英文 15 个。

## 建议的修正优先级

**P0：韩语筛选为空，会回退为全量错误语言**

Doubao、MiniMax、Qwen 三家在 `ko` 下仓库计数都是 0。

1. Qwen：4 个 `_v3.1` 多语种音色补 `.korean`（只改数据）。这是三家中改动最小的。
2. MiniMax：加入一组 `Korean_*` 精选，并在韩语时传 `language_boost: "Korean"`。
3. Doubao：加入 4 个 `ko_*_uranus_bigtts`。`DoubaoSpeechSynthesizer` 在韩语时需传 `explicit_language: "ko"`；如果要给 `zh_*_bigtts` 补 `.korean`，同样依赖这一项。

**P1：语言标注与官方不符，导致 en 筛选下漏选**

4. Qwen 3.0 的 9 个中文音色补 `additionalLanguages: [.english]`。
5. Doubao `zh_*_bigtts`：官方写“支持30+语种识别”。是否补 `.english` 属于产品取舍，官方说能用但更推荐英文音色；建议不补，在英文下优先展示专属英文音色。

**P2：数量缺口，补日语、英语专属音色**

6. Doubao：加入 9 个 `ja_*_uranus_bigtts`。现在日语下只有“中文音色说日语”，没有日语母语音色。英文从表二挑几个非名人命名的音色。
7. MiniMax：补日文 9 个，英文和中文各精选若干。
8. Qwen：3.1 精品英文 15 个可以补一批。它们需要 `requiredModel: styledModel`，因为不同模型的音色不能混用。

**P3：先实测再决定**

9. Edge：先在 Sonori 当前的令牌通道上实测 `zh-CN-XiaoxiaoMultilingualNeural` 和一个 ko-KR、一个 ja-JP Standard 音色，确认可用后再扩充，并把多语言音色标为 `nil`。

**无需改动**

- OpenAI、Gemini、Grok、MiMo。
- Grok 动态拉取忽略 `language` 字段是正确的，应保持；可在代码旁注明原因：官方示例中每个音色都写 `en`，与指南矛盾。

## 未能取得一手来源或官方未标注的项

- Edge：微软没有公开 Edge 朗读或 Translator 令牌通道的音色清单。只能用 Azure 官方音色表作替代，可用性待实测。
- MiniMax：完整的可用音色只能通过 `get_voice`（需要密钥）获取，静态页面不全。
- Qwen：3.1「多语种与方言音色」的普通话和英文能力、「其他系统音色」27 个的语言，官方都没有标注；3.0 的 500 多个基础音色只以 Excel 发布，本次未核对。
- xAI：列音色接口的 `language` 字段语义与指南矛盾，官方没有解释。
