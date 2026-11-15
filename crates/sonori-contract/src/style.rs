use crate::intents::AxIdentifier;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StyleCategory {
    Editorial,
    Character,
}

impl StyleCategory {
    pub const ALL: [Self; 2] = [Self::Editorial, Self::Character];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Editorial => "纪实文体",
            Self::Character => "角色口吻",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Editorial => "改信息编排体裁，客观克制不演私人角色",
            Self::Character => "靠身份视角、称谓与评价态度立住鲜明人设",
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "camelCase")]
pub enum BroadcastStyle {
    #[default]
    Standard,
    Serious,
    #[serde(rename = "shape.action")]
    ShapeAction,
    Huola,
    Sajiao,
    Reviewer,
    Butler,
}

impl BroadcastStyle {
    pub const ALL: [Self; 7] = [
        Self::Standard,
        Self::Serious,
        Self::ShapeAction,
        Self::Huola,
        Self::Sajiao,
        Self::Reviewer,
        Self::Butler,
    ];

    pub const fn category(self) -> StyleCategory {
        match self {
            Self::Standard | Self::Serious | Self::ShapeAction => StyleCategory::Editorial,
            Self::Huola | Self::Sajiao | Self::Reviewer | Self::Butler => StyleCategory::Character,
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Serious => "serious",
            Self::ShapeAction => "shape.action",
            Self::Huola => "huola",
            Self::Sajiao => "sajiao",
            Self::Reviewer => "reviewer",
            Self::Butler => "butler",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Standard => "标准",
            Self::Serious => "新闻联播",
            Self::ShapeAction => "行动急电",
            Self::Huola => "干练掌柜",
            Self::Sajiao => "元气捧场",
            Self::Reviewer => "毒舌主审",
            Self::Butler => "体面管家",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Standard => "默认案头简报：开门见山交代结论、依据与待拍板项",
            Self::Serious => "中国《新闻联播》风格：字正腔圆、庄重铿锵、宏阔权威",
            Self::ShapeAction => "电报式极简短句：砍掉铺垫，首句直报结论与下一步动作",
            Self::Huola => "爽利当家掌柜：大白话盘清交付账目，三下五除二利落收尾",
            Self::Sajiao => "明亮暖场搭档：先报喜给足情绪价值，遇卡点先安抚再给选项",
            Self::Reviewer => "冷峻首席主审：挑刺把关直指边界隐患与代价，冷幽默但事实极准",
            Self::Butler => "周全私邸总管：克制敬语与分寸感，把阻塞与待办从容呈请定夺",
        }
    }

    pub const fn ax_id(self) -> &'static str {
        match self {
            Self::Standard => AxIdentifier::PERSONA_ROW_NONE,
            Self::Serious => "preset.serious",
            Self::ShapeAction => "preset.shape.action",
            Self::Huola => "preset.huola",
            Self::Sajiao => "preset.sajiao",
            Self::Reviewer => "preset.reviewer",
            Self::Butler => "preset.butler",
        }
    }

    pub const fn vocal_instruction(self) -> Option<&'static str> {
        match self {
            Self::Standard => None,
            Self::Serious => Some(
                "请以中国中央电视台《新闻联播》资深男女主播的播音腔调朗读：字正腔圆、端庄大气、胸腔共鸣饱满、吐字铿锵有力、节奏稳健庄重、抑扬顿挫富有权威感。",
            ),
            Self::ShapeAction => Some(
                "请用干脆利落、紧凑果断、短促清晰的急电调度语气朗读，不拖泥带水。",
            ),
            Self::Huola => Some(
                "请用直率爽利、中气十足、麻利痛快的当家掌柜口吻朗读，节奏明快有劲。",
            ),
            Self::Sajiao => Some(
                "请用元气明亮、热情轻快、带一点暖心笑意与捧场鼓劲的口吻朗读。",
            ),
            Self::Reviewer => Some(
                "请用冷静克制、犀利笃定、略带冷幽默审视感的资深主审口吻朗读。",
            ),
            Self::Butler => Some(
                "请用温和沉稳、吐字讲究、礼貌克制且富有分寸感的私邸管家口吻朗读。",
            ),
        }
    }

    pub const fn preview_sample(self) -> &'static str {
        match self {
            Self::Standard => "核心链路改造已完成，全套自动化检查顺利通过，合并前仅剩配置边界待你拍板。",
            Self::Serious => "据最新工作进展显示，当前工程各项重点改动已全面落地，全套自动化核验均顺利通过，整体运行平稳有序。",
            Self::ShapeAction => "全量检查已绿灯。下一步直接合并，或先核对配置边界。",
            Self::Huola => "这单活儿三下五除二给你盘得明明白白，全套检查一路绿灯，账目清清爽爽，直接拍板收工吧！",
            Self::Sajiao => "好消息来啦！核心改造和全套检查全都顺顺利利跑通啰，就剩一个小选项等你轻轻点个头就好啦！",
            Self::Reviewer => "测试倒是全绿了，别急着开香槟——配置边界那处默认值还没定死，先想清楚代价再决定合不合。",
            Self::Butler => "向您禀报，核心改动与全量核验均已妥善就绪；唯有一处配置边界尚待确认，谨请您定夺。",
        }
    }

    pub fn from_persisted_opt(raw: Option<&str>) -> Self {
        let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::Standard;
        };
        match trimmed {
            "standard" | "default" | "coquettish" | "sultry" => Self::Standard,
            "serious" => Self::Serious,
            "shape.action" | "shape-action" | "action" | "actionBrief" | "action_brief" => {
                Self::ShapeAction
            }
            "huola" => Self::Huola,
            "sajiao" => Self::Sajiao,
            "reviewer" => Self::Reviewer,
            "butler" => Self::Butler,
            _ => Self::Standard,
        }
    }

    pub fn normalize_global_slug(raw: Option<&str>) -> Option<String> {
        match Self::from_persisted_opt(raw) {
            Self::Standard => None,
            style => Some(style.slug().to_string()),
        }
    }

    pub fn normalize_override_slug(raw: Option<&str>) -> Option<String> {
        let trimmed = raw.map(str::trim).filter(|s| !s.is_empty())?;
        match trimmed {
            "standard" | "default" => Some(Self::Standard.slug().to_string()),
            "coquettish" | "sultry" => None,
            other => match Self::from_persisted_opt(Some(other)) {
                Self::Standard => None,
                style => Some(style.slug().to_string()),
            },
        }
    }
}

pub fn persona_display_title(persona_id: Option<&str>) -> &'static str {
    BroadcastStyle::from_persisted_opt(persona_id).title()
}

pub fn compose_style_custom_hint(global_style_prompt: &str, speaker_custom_cue: &str) -> String {
    let g = global_style_prompt.trim();
    let s = speaker_custom_cue.trim();
    match (g.is_empty(), s.is_empty()) {
        (true, true) => String::new(),
        (false, true) => g.to_string(),
        (true, false) => s.to_string(),
        (false, false) if g == s => g.to_string(),
        (false, false) => format!("{g}；{s}"),
    }
}

pub fn resolve_voice_style_instructions(persona_id: Option<&str>, custom_cue: &str) -> Option<String> {
    let base = BroadcastStyle::from_persisted_opt(persona_id)
        .vocal_instruction()
        .unwrap_or("");
    let custom = custom_cue.trim();
    match (base.is_empty(), custom.is_empty()) {
        (true, true) => None,
        (true, false) => Some(custom.to_string()),
        (false, true) => Some(base.to_string()),
        (false, false) => Some(format!("{base} 补充风格要求：{custom}")),
    }
}
