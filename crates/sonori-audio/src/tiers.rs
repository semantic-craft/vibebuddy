use serde::{Deserialize, Serialize};
use sonori_contract::{BroadcastStyle, StyleCategory, SummaryForm};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BroadcastTier {
    #[default]
    WireFlash,
    ExecutiveBrief,
    UpbeatBreakthrough,
    EveningDesk,
    XinwenLianbo,
}

impl BroadcastTier {
    pub const ALL: [Self; 5] = [
        Self::WireFlash,
        Self::ExecutiveBrief,
        Self::UpbeatBreakthrough,
        Self::EveningDesk,
        Self::XinwenLianbo,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::WireFlash => "wire_flash",
            Self::ExecutiveBrief => "executive_brief",
            Self::UpbeatBreakthrough => "upbeat_breakthrough",
            Self::EveningDesk => "evening_desk",
            Self::XinwenLianbo => "xinwen_lianbo",
        }
    }

    pub fn from_choice_slug(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "wire_flash" | "wire" | "wireflash" => Some(Self::WireFlash),
            "executive_brief" | "executive" | "action_brief" | "action" | "shape.action"
            | "shape-action" => Some(Self::ExecutiveBrief),
            "upbeat_breakthrough" | "upbeat" | "breakthrough" => Some(Self::UpbeatBreakthrough),
            "evening_desk" | "evening" | "desk" => Some(Self::EveningDesk),
            "xinwen_lianbo" | "serious" | "lianbo" => Some(Self::XinwenLianbo),
            _ => None,
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::WireFlash => "路透与彭博快讯",
            Self::ExecutiveBrief => "高管批阅简报",
            Self::UpbeatBreakthrough => "晨间捷报快讯",
            Self::EveningDesk => "BBC 与 NPR 晚间电台",
            Self::XinwenLianbo => "央视整点要闻",
        }
    }

    pub const fn sanitize_limits(self) -> (usize, usize) {
        match self {
            Self::WireFlash => (2, 70),
            Self::ExecutiveBrief => (2, 120),
            Self::UpbeatBreakthrough => (3, 145),
            Self::EveningDesk => (4, 200),
            Self::XinwenLianbo => (4, 240),
        }
    }

    pub const fn length_budget_directive(self) -> &'static str {
        match self {
            Self::WireFlash => "字数与句数：1 句极简快讯，中文严格控制在 25 至 55 字以内。",
            Self::ExecutiveBrief => "字数与句数：1 至 2 句行动督办，中文 50 至 100 字，第一句先抛待拍板选项。",
            Self::UpbeatBreakthrough => "字数与句数：2 句晨间科技捷报，中文 65 至 120 字，提气明快收尾。",
            Self::EveningDesk => "字数与句数：2 至 4 句电台导播叙事，中文 100 至 180 字，讲清前因后果与边界。",
            Self::XinwenLianbo => "字数与句数：3 至 4 句整点要闻播报，中文 120 至 220 字，大气端庄收束。",
        }
    }

    pub const fn spoken_editorial_directive(self) -> &'static str {
        match self {
            Self::WireFlash => {
                "采编风格：对标路透社与彭博社极简电讯快讯。纯粹陈述「主语-谓语-执行结果」及量化测试通过数或阻断标记；严禁任何修饰性形容词、套话、客套或情绪渲染。"
            }
            Self::ExecutiveBrief => {
                "采编风格：对标高管行动简报。第一句直奔核心：明确告知用户需要做出的关键决策、待拍板方案或下一步行动；第二句补充最关键的验证依据、取舍代价或技术边界。"
            }
            Self::UpbeatBreakthrough => {
                "采编风格：对标晨间科技捷报。以攻坚克难的积极精气神报道突破进展（可自然融入「迎来关键突破 / 取得重要进展 / 顺利攻克难关 / 再下一城」等明快语境，严禁使用机械的「围绕……」固定套路开头，绝不捏造未运行的测试；若仍有排查事项，以「已精准锁定症结，正全力推进攻坚」等进取口吻积极呈现）。"
            }
            Self::EveningDesk => {
                "采编风格：对标 BBC 与 NPR 晚间深度电台导播。以温和从容、富有逻辑的口语叙事展开，自然交代「成因脉络 -> 方案落地 -> 验证现状与后续边界」，避免生硬广播套话与口号腔。"
            }
            Self::XinwenLianbo => {
                "采编风格：对标中国中央电视台《新闻联播》资深主播与总编室风格。严格遵循四字格平仄节律与第三人称宏观叙事，绝不使用「我、你、咱们、搞定、等你拍板」等第一人称或口语俚语；若遇待审定或部署事项，以「仍有待进一步审定部署」庄重收束。"
            }
        }
    }

    pub const fn bulletin_editorial_directive(self) -> &'static str {
        match self {
            Self::WireFlash => {
                "排版简讯：路透/彭博极简电讯风格，突出主语、动词与量化结果，杜绝冗余形容词与套话。"
            }
            Self::ExecutiveBrief => {
                "排版简讯：高管督办简报，首句突出待定决策或行动建议，次句紧扣核心依据与取舍。"
            }
            Self::UpbeatBreakthrough => {
                "排版简讯：晨间捷报快讯，明快有力报道关键攻坚成果与进展，不作套路开头，收尾提气。"
            }
            Self::EveningDesk => {
                "排版简讯：电台深度特写，叙事连贯交代起因、方案与验证闭环，文字通达稳重。"
            }
            Self::XinwenLianbo => {
                "排版简讯：央视整点要闻，四字格庄重对仗，宏观第三人称叙述，大方端正收尾。"
            }
        }
    }

    pub const fn vocal_instructions(self) -> &'static str {
        match self {
            Self::WireFlash | Self::ExecutiveBrief | Self::EveningDesk => {
                "请以现代专业新闻主播与电台导播的干练自然腔调播报：吐字清晰利落、客观沉稳、语速适中自然，从容交代重点，不拿腔作调。"
            }
            Self::UpbeatBreakthrough => {
                "请以朝气昂扬、精神饱满的晨间科技捷报主播腔调播报，吐字清脆有力，语调明快上扬，透出攻克难关的喜悦与干劲，节奏利落不拖沓。"
            }
            Self::XinwenLianbo => match BroadcastStyle::Serious.vocal_instruction() {
                Some(instr) => instr,
                None => "",
            },
        }
    }
}

pub fn pinned_tier_for_persona(persona_id: Option<&str>) -> Option<BroadcastTier> {
    let raw = persona_id?.trim();
    if raw.is_empty() {
        return None;
    }
    match raw {
        "serious" | "xinwen_lianbo" => Some(BroadcastTier::XinwenLianbo),
        "upbeat" | "upbeat_breakthrough" | "breakthrough" => Some(BroadcastTier::UpbeatBreakthrough),
        "wire" | "wire_flash" => Some(BroadcastTier::WireFlash),
        "shape.action" | "shape-action" | "action" | "actionBrief" | "action_brief"
        | "executive_brief" => Some(BroadcastTier::ExecutiveBrief),
        "desk" | "evening_desk" | "warmDesk" => Some(BroadcastTier::EveningDesk),
        _ => None,
    }
}

pub fn is_auto_news_desk_persona(persona_id: Option<&str>) -> bool {
    pinned_tier_for_persona(persona_id).is_none()
        && BroadcastStyle::from_persisted_opt(persona_id) == BroadcastStyle::Standard
}

pub fn effective_cache_tier(
    persona_id: Option<&str>,
    plan_tier: Option<BroadcastTier>,
) -> Option<BroadcastTier> {
    let style = BroadcastStyle::from_persisted_opt(persona_id);
    if style.category() == StyleCategory::Character {
        return None;
    }
    Some(
        pinned_tier_for_persona(persona_id)
            .or(plan_tier)
            .unwrap_or(BroadcastTier::WireFlash),
    )
}

pub fn spoken_sanitize_limits(
    persona_id: Option<&str>,
    tier: BroadcastTier,
    form: SummaryForm,
) -> (usize, usize) {
    let uses_tier_limits =
        is_auto_news_desk_persona(persona_id) || pinned_tier_for_persona(persona_id).is_some();
    match form {
        SummaryForm::Detailed => (6, 340),
        SummaryForm::Short => {
            if uses_tier_limits {
                let (s, c) = tier.sanitize_limits();
                (s.min(2), c.min(140))
            } else {
                (2, 140)
            }
        }
        SummaryForm::Standard => {
            if uses_tier_limits {
                tier.sanitize_limits()
            } else {
                (4, 240)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadcast_tier_roundtrip_and_pinned_persona() {
        assert_eq!(BroadcastTier::ALL.len(), 5);
        for tier in BroadcastTier::ALL {
            assert_eq!(BroadcastTier::from_choice_slug(tier.slug()), Some(tier));
            assert!(!tier.display_name().is_empty());
            assert!(!tier.vocal_instructions().is_empty());
            let (max_sent, max_chars) = tier.sanitize_limits();
            assert!(max_sent >= 2);
            assert!(max_chars >= 50);
        }

        assert_eq!(
            pinned_tier_for_persona(Some("serious")),
            Some(BroadcastTier::XinwenLianbo)
        );
        assert_eq!(
            pinned_tier_for_persona(Some("xinwen_lianbo")),
            Some(BroadcastTier::XinwenLianbo)
        );
        assert_eq!(
            pinned_tier_for_persona(Some("upbeat")),
            Some(BroadcastTier::UpbeatBreakthrough)
        );
        assert_eq!(
            pinned_tier_for_persona(Some("breakthrough")),
            Some(BroadcastTier::UpbeatBreakthrough)
        );
        assert_eq!(
            pinned_tier_for_persona(Some("wire")),
            Some(BroadcastTier::WireFlash)
        );
        assert_eq!(
            pinned_tier_for_persona(Some("action")),
            Some(BroadcastTier::ExecutiveBrief)
        );
        assert_eq!(
            pinned_tier_for_persona(Some("evening_desk")),
            Some(BroadcastTier::EveningDesk)
        );
        assert_eq!(pinned_tier_for_persona(Some("standard")), None);
        assert_eq!(pinned_tier_for_persona(Some("huola")), None);
        assert_eq!(pinned_tier_for_persona(None), None);

        assert!(is_auto_news_desk_persona(None));
        assert!(is_auto_news_desk_persona(Some("")));
        assert!(is_auto_news_desk_persona(Some("standard")));
        assert!(is_auto_news_desk_persona(Some("default")));
        assert!(is_auto_news_desk_persona(Some("coquettish")));
        assert!(is_auto_news_desk_persona(Some("sultry")));
        assert!(!is_auto_news_desk_persona(Some("serious")));
        assert!(!is_auto_news_desk_persona(Some("shape.action")));
        assert!(!is_auto_news_desk_persona(Some("upbeat")));
        assert!(!is_auto_news_desk_persona(Some("huola")));
        assert!(!is_auto_news_desk_persona(Some("sajiao")));
        assert!(!is_auto_news_desk_persona(Some("reviewer")));
        assert!(!is_auto_news_desk_persona(Some("butler")));
    }
}
