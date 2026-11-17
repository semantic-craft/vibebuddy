use crate::tiers::BroadcastTier;
use sonori_macos_sys::MacosHttpClient;

use super::local::{plan_locally, prune_task_context};
use super::types::{
    EditorialPlan, LeadAngle, NarrativePace, TriageEndpoint, DECISION_TRIAGE_TIMEOUT_SECS,
    GEMINI_DECISIONS_URL, GEMINI_DECISION_MODEL,
};

pub fn build_decision_triage_request(
    api_key: &str,
    raw_text: &str,
    task_context: Option<&str>,
    speaker_title: &str,
) -> (String, Vec<(String, String)>, Vec<u8>) {
    let headers = vec![
        ("x-goog-api-key".to_string(), api_key.to_string()),
        ("Content-Type".to_string(), "application/json".to_string()),
    ];
    let context_str = task_context
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("无");
    let input = format!(
        "工作区：{}\n对话脉络：{}\n本轮回报：{}",
        speaker_title.trim(),
        context_str,
        raw_text.trim()
    );
    let body = serde_json::json!({
        "model": GEMINI_DECISION_MODEL,
        "input": input,
        "questions": {
            "broadcast_tier": {
                "type": "choice",
                "instructions": "选择最适合本条工程回报的新闻台阶播报风格。",
                "criteria": {
                    "wire_flash": "极简快讯：1句快速应答、单一动作完成、常规状态回执或短小测试通过",
                    "executive_brief": "高管督办：存在待用户决策、方案选择、拍板确认或明确行动建议",
                    "upbeat_breakthrough": "晨间捷报：攻坚克难转折、卡点/报错彻底排清、关键攻坚重大突破",
                    "evening_desk": "电台特写：存在阻塞报错需要讲清原委，或多步骤/深度的叙述展开",
                    "xinwen_lianbo": "整点要闻：阶段性收官、全量重大里程碑总结或宏阔成果汇总"
                }
            },
            "include_mission": {
                "type": "noul",
                "instructions": "是否需要重申立项初衷与历史已完成脉络（首轮立项或重大里程碑总结判是，第2轮及以后的确认/报错/日常判断/短回执判否）。"
            }
        }
    });
    (
        GEMINI_DECISIONS_URL.to_string(),
        headers,
        serde_json::to_vec(&body).unwrap_or_default(),
    )
}

pub fn parse_decision_triage_response(
    status: u16,
    raw_body: &[u8],
    task_context: Option<&str>,
) -> Option<EditorialPlan> {
    if status != 200 {
        return None;
    }
    let val: serde_json::Value = serde_json::from_slice(raw_body).ok()?;
    let answers = val.get("answers")?;

    let include_mission = answers
        .pointer("/include_mission/noul")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
        >= 0.5;
    let pruned_context = prune_task_context(task_context, include_mission);

    if let Some(tier_slug) = answers
        .pointer("/broadcast_tier/choice")
        .and_then(|v| v.as_str())
    {
        let confidence = answers
            .pointer("/broadcast_tier/confidence")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0);
        let mut tier = BroadcastTier::from_choice_slug(tier_slug)?;
        if confidence < 0.75 {
            tier = match tier {
                BroadcastTier::UpbeatBreakthrough => BroadcastTier::WireFlash,
                BroadcastTier::XinwenLianbo => BroadcastTier::EveningDesk,
                other => other,
            };
        }

        let explicit_angle = answers
            .pointer("/lead_angle/choice")
            .and_then(|v| v.as_str())
            .and_then(|s| match s {
                "decision_first" => Some(LeadAngle::DecisionFirst),
                "finding_first" => Some(LeadAngle::FindingFirst),
                "progress_summary" => Some(LeadAngle::ProgressSummary),
                "blocker_first" => Some(LeadAngle::BlockerFirst),
                _ => None,
            });

        let explicit_pace = answers
            .pointer("/pace/choice")
            .and_then(|v| v.as_str())
            .and_then(|s| match s {
                "terse" => Some(NarrativePace::Terse),
                "conversational" => Some(NarrativePace::Conversational),
                "thorough" => Some(NarrativePace::Thorough),
                _ => None,
            });

        let (angle, pace) = match tier {
            BroadcastTier::WireFlash => (
                explicit_angle.unwrap_or(LeadAngle::FindingFirst),
                explicit_pace.unwrap_or(NarrativePace::Terse),
            ),
            BroadcastTier::ExecutiveBrief => (
                explicit_angle.unwrap_or(LeadAngle::DecisionFirst),
                explicit_pace.unwrap_or(NarrativePace::Conversational),
            ),
            BroadcastTier::UpbeatBreakthrough => (
                explicit_angle.unwrap_or(LeadAngle::FindingFirst),
                explicit_pace.unwrap_or(NarrativePace::Conversational),
            ),
            BroadcastTier::EveningDesk => (
                explicit_angle.unwrap_or(LeadAngle::FindingFirst),
                explicit_pace.unwrap_or(NarrativePace::Thorough),
            ),
            BroadcastTier::XinwenLianbo => (
                explicit_angle.unwrap_or(LeadAngle::ProgressSummary),
                explicit_pace.unwrap_or(NarrativePace::Thorough),
            ),
        };

        return Some(EditorialPlan {
            tier,
            angle,
            pace,
            include_mission,
            pruned_context,
        });
    }

    let angle_str = answers
        .pointer("/lead_angle/choice")
        .and_then(|v| v.as_str())?;
    let (tier, angle) = match angle_str {
        "decision_first" => (BroadcastTier::ExecutiveBrief, LeadAngle::DecisionFirst),
        "finding_first" => (BroadcastTier::WireFlash, LeadAngle::FindingFirst),
        "progress_summary" => (BroadcastTier::XinwenLianbo, LeadAngle::ProgressSummary),
        "blocker_first" => (BroadcastTier::EveningDesk, LeadAngle::BlockerFirst),
        _ => return None,
    };
    let pace = match answers.pointer("/pace/choice").and_then(|v| v.as_str())? {
        "terse" => NarrativePace::Terse,
        "conversational" => NarrativePace::Conversational,
        "thorough" => NarrativePace::Thorough,
        _ => return None,
    };

    Some(EditorialPlan {
        tier,
        angle,
        pace,
        include_mission,
        pruned_context,
    })
}

pub fn resolve_editorial_plan_with_endpoint(
    endpoint: TriageEndpoint<'_>,
    raw_text: &str,
    task_context: Option<&str>,
    prepared_status: bool,
    speaker_title: &str,
    decision_triage_enabled: bool,
    gemini_api_key: Option<&str>,
) -> EditorialPlan {
    let local = plan_locally(raw_text, task_context, prepared_status);
    let Some(key) = gemini_api_key.map(str::trim).filter(|k| !k.is_empty()) else {
        return local;
    };
    if !decision_triage_enabled {
        return local;
    }
    let (_, headers, body) =
        build_decision_triage_request(key, raw_text, task_context, speaker_title);
    match MacosHttpClient::execute(endpoint.url, "POST", &headers, &body, endpoint.timeout_secs) {
        Ok((status, _, resp_body)) => {
            parse_decision_triage_response(status, &resp_body, task_context).unwrap_or(local)
        }
        Err(_) => local,
    }
}

pub fn resolve_editorial_plan(
    raw_text: &str,
    task_context: Option<&str>,
    prepared_status: bool,
    speaker_title: &str,
    decision_triage_enabled: bool,
    gemini_api_key: Option<&str>,
) -> EditorialPlan {
    resolve_editorial_plan_with_endpoint(
        TriageEndpoint {
            url: GEMINI_DECISIONS_URL,
            timeout_secs: DECISION_TRIAGE_TIMEOUT_SECS,
        },
        raw_text,
        task_context,
        prepared_status,
        speaker_title,
        decision_triage_enabled,
        gemini_api_key,
    )
}
