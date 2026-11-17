use crate::tiers::BroadcastTier;
use serde::{Deserialize, Serialize};

pub const GEMINI_DECISIONS_URL: &str = "https://generativelanguage.googleapis.com/v1beta/decisions";
pub const GEMINI_DECISION_MODEL: &str = "gemini-decision-1";
pub const DECISION_TRIAGE_TIMEOUT_SECS: f64 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeadAngle {
    DecisionFirst,
    FindingFirst,
    ProgressSummary,
    BlockerFirst,
}

impl LeadAngle {
    pub const fn guidance(self) -> &'static str {
        match self {
            Self::DecisionFirst => {
                "切入角度：先抛待决问题或选项，开篇即点明需要用户拍板什么，再补充最关键依据。"
            }
            Self::FindingFirst => {
                "切入角度：直接说结果、判断或刚落地的具体改动，省掉铺垫与背景复述。"
            }
            Self::ProgressSummary => {
                "切入角度：先定性整体进度或里程碑全貌，再串出关键步骤与下一步。"
            }
            Self::BlockerFirst => {
                "切入角度：先说清卡点、报错或异常边界及影响范围，再交代下一步打算。"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NarrativePace {
    Terse,
    Conversational,
    Thorough,
}

impl NarrativePace {
    pub const fn guidance(self) -> &'static str {
        match self {
            Self::Terse => "叙事节奏：干脆利落，1 到 2 句点完即止，绝不凑字数。",
            Self::Conversational => "叙事节奏：像熟练搭档口头同步那样自然顺口，通常 2 到 3 句。",
            Self::Thorough => "叙事节奏：有条理地展开重点依据、风险或多项待决，不遗漏关键细节。",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorialPlan {
    pub tier: BroadcastTier,
    pub angle: LeadAngle,
    pub pace: NarrativePace,
    pub include_mission: bool,
    pub pruned_context: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct TriageEndpoint<'a> {
    pub url: &'a str,
    pub timeout_secs: f64,
}
