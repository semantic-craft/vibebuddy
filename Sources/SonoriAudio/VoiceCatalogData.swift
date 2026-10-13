import Foundation

/// Voices as each vendor documents them, fetched 2026-09-09:
///
/// - Qwen — help.aliyun.com Model Studio, Qwen-Audio realtime voices and the
///   `qwen-audio-3.0-tts-flash` voice list.
/// - OpenAI — developers.openai.com: the realtime voices, and the longer
///   `/v1/audio/speech` list that adds `fable`, `nova` and `onyx`.
/// - Doubao — docs.volcengine.com/docs/6561/1257544, the 语音合成大模型 2.0
///   table (`_uranus_bigtts` / `ICL_uranus_`, the only voices `seed-tts-2.0`
///   accepts) for read-aloud, and docs/6561/1594356 for the realtime O2.0
///   voices, which are a different set (`_jupiter_bigtts`).
///
/// Voices the vendor tags as platform IP (Volcengine's 抖音同款 / 剪映同款 /
/// 豆包同款 / 番茄小说同款 / 猫箱同款 — 佩奇猪, 四郎, 擎苍, 直率英子 and the
/// rest) are **not written here at all**, rather than collected and filtered:
/// we do not want to ship a licensing question, and Volcengine retires them
/// (a batch went on 2026-06-30). Custom voice ID covers anything absent —
/// cloned voices, newly released ones, and these.
extension VoiceCatalog {
    static let catalog: [Key: [CatalogVoice]] = [
        Key(.readAloud, .mimo): [
            .init("茉莉", "茉莉", language: .chinese, category: "中文", core: true, gender: .female),
            .init("冰糖", "冰糖", language: .chinese, category: "中文", gender: .female),
            .init("苏打", "苏打", language: .chinese, category: "中文", gender: .male),
            .init("白桦", "白桦", language: .chinese, category: "中文", gender: .male),
            .init("Mia", "Mia", language: .english, category: "English", gender: .female),
            .init("Chloe", "Chloe", language: .english, category: "English", gender: .female),
            .init("Milo", "Milo", language: .english, category: "English", gender: .male),
            .init("Dean", "Dean", language: .english, category: "English", gender: .male),
        ],
        // Official TTS catalog, checked 2026-10-12. All built-in voices are multilingual.
        // https://docs.x.ai/developers/model-capabilities/audio/text-to-speech
        Key(.readAloud, .grok): [
            "ara", "eve", "leo", "rex", "sal", "carina", "zagan", "helix",
            "orion", "luna", "iris", "altair", "zenith", "perseus", "helios",
            "lux", "kepler", "rigel", "cosmo", "celeste", "ursa", "sirius",
            "lumen", "castor", "naksh", "atlas", "aurora", "liora"
        ].map {
            CatalogVoice($0, $0.capitalized, category: "多语言", core: $0 == "eve")
        },
        Key(.readAloud, .edgeTTS): [
            .init("ko-KR-SunHiNeural", "선히 (SunHi)", "韩语女声", language: .korean, category: "한국어", core: true),
            .init("ko-KR-InJoonNeural", "인준 (InJoon)", "韩语男声", language: .korean, category: "한국어"),
            .init("zh-CN-XiaoxiaoNeural", "晓晓 (Xiaoxiao)", "温暖亲切、通用女声", language: .chinese, category: "中文 (普通话)", core: true),
            .init("zh-CN-YunxiNeural", "云希 (Yunxi)", "阳光沉稳、通用男声", language: .chinese, category: "中文 (普通话)", core: true),
            .init("zh-CN-YunjianNeural", "云健 (Yunjian)", "影视解说、浑厚男声", language: .chinese, category: "中文 (普通话)"),
            .init("zh-CN-XiaoyiNeural", "小艺 (Xiaoyi)", "清晰明朗、播报女声", language: .chinese, category: "中文 (普通话)"),
            .init("zh-HK-HiuGaaiNeural", "晓佳 (HiuGaai)", "粤语女声", language: .chinese, category: "粤语 (香港)"),
            .init("zh-TW-HsiaoChenNeural", "晓臻 (HsiaoChen)", "台湾国语女声", language: .chinese, category: "中文 (台湾)"),
            .init("en-US-JennyNeural", "Jenny", "Natural, engaging female voice", language: .english, category: "English (US)", core: true),
            .init("en-US-GuyNeural", "Guy", "Casual, natural male voice", language: .english, category: "English (US)", core: true),
            .init("ja-JP-NanamiNeural", "七海 (Nanami)", "明るく自然な女性の声", language: .japanese, category: "日本語", core: true),
            .init("ja-JP-KeitaNeural", "圭太 (Keita)", "落ち着いた自然な男性の声", language: .japanese, category: "日本語"),
        ],
        // Kore verified by the google-genai 2.25.0 Live acceptance probe.
        Key(.conversation, .gemini): [
            .init("Kore", "Kore", category: "Live voices"),
        ],
        // All 30 Gemini prebuilt studio voices, multilingual (Japanese included).
        // Traits: https://ai.google.dev/gemini-api/docs/speech-generation (2026-10-13)
        // Genders: https://cloud.google.com/text-to-speech/docs/chirp3-hd (same voice names)
        Key(.readAloud, .gemini): [
            .init("Zephyr", "Zephyr", "Bright", category: "Studio voices", core: false, gender: .female),
            .init("Puck", "Puck", "Upbeat", category: "Studio voices", core: false, gender: .male),
            .init("Charon", "Charon", "Informative", category: "Studio voices", core: false, gender: .male),
            .init("Kore", "Kore", "Firm", category: "Studio voices", core: true, gender: .female),
            .init("Fenrir", "Fenrir", "Excitable", category: "Studio voices", core: false, gender: .male),
            .init("Leda", "Leda", "Youthful", category: "Studio voices", core: false, gender: .female),
            .init("Orus", "Orus", "Firm", category: "Studio voices", core: false, gender: .male),
            .init("Aoede", "Aoede", "Breezy", category: "Studio voices", core: false, gender: .female),
            .init("Callirrhoe", "Callirrhoe", "Easy-going", category: "Studio voices", core: false, gender: .female),
            .init("Autonoe", "Autonoe", "Bright", category: "Studio voices", core: false, gender: .female),
            .init("Enceladus", "Enceladus", "Breathy", category: "Studio voices", core: false, gender: .male),
            .init("Iapetus", "Iapetus", "Clear", category: "Studio voices", core: false, gender: .male),
            .init("Umbriel", "Umbriel", "Easy-going", category: "Studio voices", core: false, gender: .male),
            .init("Algieba", "Algieba", "Smooth", category: "Studio voices", core: false, gender: .male),
            .init("Despina", "Despina", "Smooth", category: "Studio voices", core: false, gender: .female),
            .init("Erinome", "Erinome", "Clear", category: "Studio voices", core: false, gender: .female),
            .init("Algenib", "Algenib", "Gravelly", category: "Studio voices", core: false, gender: .male),
            .init("Rasalgethi", "Rasalgethi", "Informative", category: "Studio voices", core: false, gender: .male),
            .init("Laomedeia", "Laomedeia", "Upbeat", category: "Studio voices", core: false, gender: .female),
            .init("Achernar", "Achernar", "Soft", category: "Studio voices", core: false, gender: .female),
            .init("Alnilam", "Alnilam", "Firm", category: "Studio voices", core: false, gender: .male),
            .init("Schedar", "Schedar", "Even", category: "Studio voices", core: false, gender: .male),
            .init("Gacrux", "Gacrux", "Mature", category: "Studio voices", core: false, gender: .female),
            .init("Pulcherrima", "Pulcherrima", "Forward", category: "Studio voices", core: false, gender: .female),
            .init("Achird", "Achird", "Friendly", category: "Studio voices", core: false, gender: .male),
            .init("Zubenelgenubi", "Zubenelgenubi", "Casual", category: "Studio voices", core: false, gender: .male),
            .init("Vindemiatrix", "Vindemiatrix", "Gentle", category: "Studio voices", core: false, gender: .female),
            .init("Sadachbia", "Sadachbia", "Lively", category: "Studio voices", core: false, gender: .male),
            .init("Sadaltager", "Sadaltager", "Knowledgeable", category: "Studio voices", core: false, gender: .male),
            .init("Sulafat", "Sulafat", "Warm", category: "Studio voices", core: false, gender: .female),
        ],
        // MiniMax official system voices; Japanese presets checked 2026-10-10.
        // https://platform.minimax.cn/docs/faq/system-voice-id
        Key(.readAloud, .minimax): [
            .init("Chinese (Mandarin)_News_Anchor", "新闻女声", language: .chinese, category: "中文"),
            .init("diadia_xuemei", "嗲嗲学妹", language: .chinese, category: "中文"),
            .init("wumei_yujie", "妩媚御姐", language: .chinese, category: "中文"),
            .init("female-shaonv", "少女", language: .chinese, category: "中文"),
            .init("female-yujie", "御姐", language: .chinese, category: "中文"),
            .init("male-qn-qingse", "青涩青年", language: .chinese, category: "中文"),
            .init("English_Trustworthy_Man", "Trustworthy Man", language: .english, category: "English"),
            .init("English_Graceful_Lady", "Graceful Lady", language: .english, category: "English"),
            .init("Japanese_CalmLady", "Calm Lady", "落ち着いた女性", language: .japanese, category: "日本語"),
            .init("Japanese_KindLady", "Kind Lady", "優しい女性", language: .japanese, category: "日本語"),
            .init("Japanese_DependableWoman", "Dependable Woman", "頼れる女性", language: .japanese, category: "日本語"),
            .init("Japanese_GentleButler", "Gentle Butler", "穏やかな執事", language: .japanese, category: "日本語"),
            .init("Japanese_IntellectualSenior", "Intellectual Senior", "知的な先輩", language: .japanese, category: "日本語"),
            .init("Japanese_OptimisticYouth", "Optimistic Youth", "明るい青年", language: .japanese, category: "日本語"),
        ],
        // MARK: Qwen

        Key(.conversation, .qwen): [
            .init("longanqian", "龙安茜", "Default system voice", language: .chinese, category: "系统音色", core: true),
            .init("longanlingxin", "龙安灵心", "Warm, confiding", language: .chinese, category: "系统音色", core: true),
            .init("longanlingxi", "龙安灵希", "Sweet, cheerful", language: .chinese, category: "系统音色", core: true),
            .init("longanxiaoxin", "龙安小昕", "Friendly, lively", language: .chinese, category: "系统音色", core: true),
            .init("longanlufeng", "龙安鲁风", "Bright, outgoing", language: .chinese, category: "系统音色", core: true),
        ],
        Key(.readAloud, .qwen): [
            .init("longanfengyue", "龙安风悦", "Natural and warm", language: .chinese, category: "社交陪伴", core: true),
            .init("longanyuanfei", "龙安元妃", "Proud, imperial", language: .chinese, category: "社交陪伴", core: true),
            .init("longanlingxi", "龙安灵希", "Sweet, cheerful", language: .chinese, category: "社交陪伴", core: true),
            .init("longanxiaoxin", "龙安小昕", "Friendly, lively", language: .chinese, category: "社交陪伴", core: true),
            .init("longanhuan_v3.6", "龙安欢", "Bright and easy", language: .chinese, category: "社交陪伴", core: true),
            // The reason this ticket exists: an English summary read by a
            // Chinese voice. These three are the vendor's English tier.
            .init("loongmary", "Mary", "Warm British", language: .english, category: "语音助手", core: true),
            .init("loongeva_v3.6", "Eva", "Bright American", language: .english, category: "语音助手", core: true),
            .init("loongjohn", "John", "Steady, friendly American", language: .english, category: "语音助手", core: true),
            .init("longjielidou_v3.6", "龙杰力豆", "Innocent boy", language: .chinese, category: "儿童陪伴"),
            .init("longpaopao_v3.6", "龙泡泡", "Soft and cute", language: .chinese, category: "儿童陪伴"),
            .init("longhuohuo_v3.6", "龙火火", "Mischievous boy", language: .chinese, category: "角色音"),
            .init("longchuanshu_v3.6", "龙川叔", "Sichuan-accented uncle", language: .chinese, category: "角色音"),
            // Japanese shortlist uses the documented 3.1 multilingual family.
            // https://help.aliyun.com/zh/model-studio/qwen-audio-tts-voice-list (2026-10-10)
            .init("longanfengyue_v3.1", "龙安风悦 3.1", "日本語・多語種", language: .japanese, category: "日本語", core: true, requiredModel: QwenSpeechSynthesizer.styledModel, gender: .female),
            .init("longanlingxin_v3.1", "龙安灵心 3.1", "日本語・多語種", language: .japanese, category: "日本語", core: true, requiredModel: QwenSpeechSynthesizer.styledModel, gender: .female),
            .init("longanhuan_v3.1", "龙安欢 3.1", "日本語・多語種", language: .japanese, category: "日本語", core: true, requiredModel: QwenSpeechSynthesizer.styledModel, gender: .female),
            .init("xunanchuan_v3.1", "许南川 3.1", "男性・日本語・多語種", language: .japanese, category: "日本語", core: true, requiredModel: QwenSpeechSynthesizer.styledModel, gender: .male),
            // Persona voices VibeBuddy's styles switch to (Beijing endpoint, 3.1 only).
            .init("xiaoxingzhi_v3.1", "严肃播报 3.1", "风格音色 · 严肃", language: .chinese, category: "风格音色", requiredModel: QwenSpeechSynthesizer.styledModel),
            .init("anyuqing_v3.1", "撒娇 3.1", "风格音色 · 撒娇", language: .chinese, category: "风格音色", requiredModel: QwenSpeechSynthesizer.styledModel, gender: .female),
            .init("anruorou_v3.1", "慵懒 3.1", "风格音色 · 慵懒", language: .chinese, category: "风格音色", requiredModel: QwenSpeechSynthesizer.styledModel, gender: .female),
        ],

        // MARK: OpenAI — realtime is ten, speech is thirteen.

        Key(.conversation, .openai): openAI([
            "marin", "cedar", "alloy", "ash", "ballad", "coral", "echo", "sage", "shimmer", "verse",
        ], category: "Realtime voices"),
        Key(.readAloud, .openai): openAI([
            "marin", "cedar", "alloy", "ash", "ballad", "coral", "echo",
            "fable", "nova", "onyx", "sage", "shimmer", "verse",
        ], category: "Speech voices"),

        // MARK: Doubao — realtime O2.0 and TTS 2.0 are different families.

        Key(.conversation, .doubao): [
            .init("zh_female_vv_jupiter_bigtts", "Vivi", "Lively, eager to share", language: .chinese, category: "精品音色", core: true),
            .init("zh_female_xiaohe_jupiter_bigtts", "小何", "Sweet, Taiwanese accent", language: .chinese, category: "精品音色", core: true),
            .init("zh_male_yunzhou_jupiter_bigtts", "云舟", "Crisp and steady", language: .chinese, category: "精品音色", core: true),
            .init("zh_male_xiaotian_jupiter_bigtts", "小天", "Crisp, magnetic", language: .chinese, category: "精品音色", core: true),
            .init("en_male_tim_uranus_bigtts", "Tim", "US English", language: .english, category: "多语种", core: true),
            .init("en_female_dacey_uranus_bigtts", "Dacey", "US English", language: .english, category: "多语种", core: true),
            .init("en_female_stokie_uranus_bigtts", "Stokie", "US English", language: .english, category: "多语种", core: true),
        ],
        Key(.readAloud, .doubao): [
            .init("zh_female_vv_uranus_bigtts", "Vivi 2.0", "Emotional range, ASMR", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_female_xiaohe_uranus_bigtts", "小何 2.0", "Emotional range, ASMR", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_male_m191_uranus_bigtts", "云舟 2.0", "Emotional range, ASMR", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_male_taocheng_uranus_bigtts", "小天 2.0", "Crisp, magnetic", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_male_liufei_uranus_bigtts", "刘飞 2.0", "Steady narrator", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_female_qingxinnvsheng_uranus_bigtts", "清新女声 2.0", "Fresh, clear", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_female_tianmeixiaoyuan_uranus_bigtts", "甜美小源 2.0", "Sweet", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_female_tianmeitaozi_uranus_bigtts", "甜美桃子 2.0", "Sweet", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_female_sophie_uranus_bigtts", "魅力苏菲 2.0", "Charming", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_female_linjianvhai_uranus_bigtts", "邻家女孩 2.0", "Girl next door", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_female_meilinvyou_uranus_bigtts", "魅力女友 2.0", "Charming", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_female_qiaopinv_uranus_bigtts", "俏皮女声 2.0", "Playful", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_female_shuangkuaisisi_uranus_bigtts", "爽快思思 2.0", "Brisk", language: .chinese, category: "通用场景", core: true, additionalLanguages: [.japanese]),
            .init("zh_male_wennuanahu_uranus_bigtts", "温暖阿虎 2.0", "Warm, conversational", language: .chinese, category: "语音闲聊", core: true, additionalLanguages: [.japanese]),
            .init("en_male_tim_uranus_bigtts", "Tim", "US English", language: .english, category: "多语种", core: true),
            .init("en_female_dacey_uranus_bigtts", "Dacey", "US English", language: .english, category: "多语种", core: true),
            .init("en_female_stokie_uranus_bigtts", "Stokie", "US English", language: .english, category: "多语种", core: true),
            .init("ICL_uranus_en_female_charlie_tob", "Charlie 2.0", "US English", language: .english, category: "多语种"),
            .init("ICL_uranus_en_male_ethan_tob", "Ethan 2.0", "Australian English", language: .english, category: "多语种"),
            .init("ICL_uranus_en_male_alastor_tob", "Alastor 2.0", "British English", language: .english, category: "多语种"),
            .init("ICL_uranus_en_male_noah_tob", "Noah 2.0", "US English", language: .english, category: "多语种"),
            .init("zh_female_cancan_uranus_bigtts", "知性灿灿 2.0", "Composed", language: .chinese, category: "角色扮演", additionalLanguages: [.japanese]),
            .init("zh_female_sajiaoxuemei_uranus_bigtts", "撒娇学妹 2.0", "Coy", language: .chinese, category: "角色扮演", additionalLanguages: [.japanese]),
            .init("zh_female_kefunvsheng_uranus_bigtts", "暖阳女声 2.0", "Customer service", language: .chinese, category: "客服场景", additionalLanguages: [.japanese]),
            .init("zh_female_xiaoxue_uranus_bigtts", "儿童绘本 2.0", "Picture books", language: .chinese, category: "有声阅读", additionalLanguages: [.japanese]),
            .init("zh_female_zhixingnv_uranus_bigtts", "知性女声 2.0", "风格音色 · 严肃", language: .chinese, category: "风格音色", additionalLanguages: [.japanese], gender: .female),
            .init("zh_female_jitangnv_uranus_bigtts", "鸡汤女 2.0", "Inspirational narration", language: .chinese, category: "视频配音", additionalLanguages: [.japanese]),
        ],
    ]

    /// OpenAI documents no per-voice language, and recommends `marin`/`cedar`.
    private static func openAI(_ ids: [String], category: String) -> [CatalogVoice] {
        ids.map {
            .init($0, $0, ($0 == "marin" || $0 == "cedar") ? "Recommended by OpenAI" : "",
                  category: category, core: true)
        }
    }
}
