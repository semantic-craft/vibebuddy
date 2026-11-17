use crate::tiers::BroadcastTier;

use super::types::{EditorialPlan, LeadAngle, NarrativePace};

pub fn prune_task_context(task_context: Option<&str>, include_mission: bool) -> Option<String> {
    let raw = task_context.map(str::trim).filter(|s| !s.is_empty())?;
    if include_mission {
        return Some(raw.to_string());
    }
    let kept: Vec<&str> = raw
        .split('|')
        .map(str::trim)
        .filter(|seg| !seg.is_empty() && !is_mission_context_segment(seg))
        .collect();
    (!kept.is_empty()).then(|| kept.join(" | "))
}

fn is_mission_context_segment(seg: &str) -> bool {
    const PREFIXES: [&str; 6] = [
        "立项初衷=",
        "立项初衷:",
        "立项初衷：",
        "已完成脉络=",
        "已完成脉络:",
        "已完成脉络：",
    ];
    PREFIXES.iter().any(|p| seg.starts_with(p))
}

fn context_field<'a>(task_context: Option<&'a str>, keys: &[&str]) -> Option<&'a str> {
    let ctx = task_context?;
    for seg in ctx.split('|').map(str::trim) {
        for key in keys {
            if let Some(rest) = seg.strip_prefix(key) {
                let val = rest.trim();
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    None
}

fn parse_turn_number(task_context: Option<&str>) -> u32 {
    let Some(val) = context_field(task_context, &["会话轮次=", "会话轮次:", "会话轮次："]) else {
        return 1;
    };
    let digits: String = val.chars().take_while(|c| !c.is_ascii_digit()).collect();
    let num_str: String = val[digits.len()..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    num_str.parse::<u32>().ok().filter(|&n| n >= 1).unwrap_or(1)
}

fn detect_blocker_signal(raw_text: &str) -> bool {
    let mut scrubbed = raw_text.to_ascii_lowercase();
    for benign in [
        "0 failed", "0 error", "0 errors", "no error", "no errors", "without error", "无报错",
        "无错误", "无异常", "没有报错", "没有错误", "没有异常", "未报错", "未出错",
        "已修复报错", "报错已修复", "已修复失败", "失败已修复", "已修复阻塞", "阻塞已修复",
        "已修复异常", "异常已修复", "已修复超时", "超时已修复", "已修复错误", "错误已修复",
        "修复了报错", "修复了阻塞", "修复了超时", "修复了异常", "修复了死锁", "解决了报错",
        "解决了阻塞", "解决了超时", "不再报错", "不再阻塞", "不再超时", "不再失败",
        "报错已解决", "错误已解决", "异常已解决", "问题已解决", "阻塞已解除", "卡点已解",
        "死锁已排清", "彻底修复", "已修复", "已解决", "顺利攻克", "彻底攻克",
    ] {
        scrubbed = scrubbed.replace(benign, " ");
    }
    [
        "失败", "报错", "错误", "阻塞", "卡住", "无法", "崩溃", "异常", "超时", "拒绝", "panic",
        "failed", "failure", "error:", "blocked", "timeout", "exception",
    ]
    .iter()
    .any(|kw| scrubbed.contains(kw))
}

fn detect_decision_signal(raw_text: &str, has_pending_context: bool) -> bool {
    if has_pending_context || raw_text.contains('？') || raw_text.contains('?') {
        return true;
    }
    let lower = raw_text.to_ascii_lowercase();
    [
        "请确认", "等你拍板", "是否", "要不要", "选哪", "哪个方案", "怎么处理", "批准",
        "approve", "confirm", "which option", "should i",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

pub fn measure_substantive_prose(raw_text: &str) -> (usize, usize) {
    let mut chars = 0;
    let mut lines = 0;
    let mut in_fence = false;

    for raw_line in raw_text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || trimmed.is_empty() {
            continue;
        }

        if trimmed.len() >= 3
            && trimmed
                .chars()
                .all(|c| matches!(c, '=' | '-' | '*' | '#' | '_' | '/' | '+'))
        {
            continue;
        }

        const SKIP_PREFIXES: [&str; 18] = [
            "$ ", "> ", "running ", "test ", "Compiling ", "Finished ", "Checking ", "Blocking ",
            "error[", "warning:", "--> ", "at ", "test result:", "PASS ", "FAIL ", "Doc-tests ",
            "stack backtrace:", "failures:",
        ];
        if SKIP_PREFIXES.iter().any(|p| trimmed.starts_with(p))
            || (trimmed.starts_with("thread '") && trimmed.contains("' panicked at"))
        {
            continue;
        }

        chars += trimmed.chars().count();
        lines += 1;
    }

    (chars, lines)
}

pub fn detect_pass_signal(raw_text: &str) -> bool {
    let lower = raw_text.to_ascii_lowercase();
    for neg in [
        "未通过",
        "未跑通",
        "未能通过",
        "未解决",
        "未修复",
        "0 passed",
        "0/0 passed",
    ] {
        if lower.contains(neg) {
            return false;
        }
    }
    const PASS_KEYWORDS: [&str; 13] = [
        "全部通过",
        "均已通过",
        "测试通过",
        "验证通过",
        "回归通过",
        "全绿",
        "跑通",
        "顺利通过",
        "已修复",
        "已解决",
        "all tests passed",
        "passed",
        "exit 0",
    ];
    PASS_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

pub fn detect_breakthrough_turnaround(raw_text: &str, task_context: Option<&str>) -> bool {
    if !detect_pass_signal(raw_text) {
        return false;
    }
    const TURNAROUND_PHRASES: [&str; 9] = [
        "终于跑通",
        "彻底攻克",
        "彻底修复",
        "卡点已解",
        "死锁已排清",
        "报错已解决",
        "顺利攻克",
        "关键突破",
        "迎来突破",
    ];
    if TURNAROUND_PHRASES.iter().any(|kw| raw_text.contains(kw)) {
        return true;
    }
    let turn_number = parse_turn_number(task_context);
    let ctx = task_context.unwrap_or("");
    const PRIOR_DEBUG_KEYWORDS: [&str; 14] = [
        "报错", "失败", "异常", "阻塞", "卡住", "卡点", "死锁", "超时", "修复", "排障", "排查",
        "重试", "fix", "bug",
    ];
    let ctx_has_debug_keywords = PRIOR_DEBUG_KEYWORDS
        .iter()
        .any(|kw| ctx.to_ascii_lowercase().contains(&kw.to_ascii_lowercase()));
    let in_segments = context_field(
        task_context,
        &[
            "已完成脉络=",
            "已完成脉络:",
            "已完成脉络：",
            "本轮指令=",
            "本轮指令:",
            "本轮指令：",
        ],
    )
    .map(|seg| {
        PRIOR_DEBUG_KEYWORDS
            .iter()
            .any(|kw| seg.to_ascii_lowercase().contains(&kw.to_ascii_lowercase()))
    })
    .unwrap_or(false);
    (turn_number >= 2 && ctx_has_debug_keywords) || in_segments
}

pub fn plan_locally(
    raw_text: &str,
    task_context: Option<&str>,
    prepared_status: bool,
) -> EditorialPlan {
    let turn_number = parse_turn_number(task_context);
    let has_pending_context =
        context_field(task_context, &["待确认事项=", "待确认事项:", "待确认事项："]).is_some();
    let trimmed = raw_text.trim();
    let (prose_chars, prose_lines) = measure_substantive_prose(trimmed);

    if prepared_status {
        let pruned_context = prune_task_context(task_context, false);
        return EditorialPlan {
            tier: BroadcastTier::WireFlash,
            angle: LeadAngle::FindingFirst,
            pace: NarrativePace::Terse,
            include_mission: false,
            pruned_context,
        };
    }

    let has_decision = detect_decision_signal(trimmed, has_pending_context);
    let has_blocker = detect_blocker_signal(trimmed);

    const MILESTONE_KEYWORDS: [&str; 6] = [
        "里程碑",
        "阶段性",
        "全量",
        "全面重构",
        "架构演进",
        "阶段总结",
    ];
    let milestone_kw = MILESTONE_KEYWORDS.iter().any(|kw| trimmed.contains(kw));
    let strong_milestone_kw = trimmed.contains("里程碑总结")
        || trimmed.contains("阶段性总结")
        || (milestone_kw && prose_chars >= 180);

    let is_milestone_wrapup = !has_decision
        && !has_blocker
        && ((turn_number >= 2 && ((prose_chars >= 200 && detect_pass_signal(trimmed)) || milestone_kw))
            || (turn_number == 1 && strong_milestone_kw));

    let is_breakthrough = !has_decision
        && !has_blocker
        && !is_milestone_wrapup
        && detect_breakthrough_turnaround(trimmed, task_context);

    let (tier, angle, pace) = if has_decision {
        let pace = if prose_chars <= 80 {
            NarrativePace::Terse
        } else {
            NarrativePace::Conversational
        };
        (BroadcastTier::ExecutiveBrief, LeadAngle::DecisionFirst, pace)
    } else if has_blocker {
        let pace = if prose_chars >= 180 {
            NarrativePace::Thorough
        } else {
            NarrativePace::Conversational
        };
        (BroadcastTier::EveningDesk, LeadAngle::BlockerFirst, pace)
    } else if is_milestone_wrapup {
        (
            BroadcastTier::XinwenLianbo,
            LeadAngle::ProgressSummary,
            NarrativePace::Thorough,
        )
    } else if is_breakthrough {
        (
            BroadcastTier::UpbeatBreakthrough,
            LeadAngle::FindingFirst,
            NarrativePace::Conversational,
        )
    } else if prose_chars >= 150 || prose_lines >= 4 {
        let angle = if turn_number <= 1 {
            LeadAngle::ProgressSummary
        } else {
            LeadAngle::FindingFirst
        };
        (BroadcastTier::EveningDesk, angle, NarrativePace::Thorough)
    } else {
        let angle = if turn_number <= 1 {
            LeadAngle::ProgressSummary
        } else {
            LeadAngle::FindingFirst
        };
        (BroadcastTier::WireFlash, angle, NarrativePace::Terse)
    };

    let include_mission = turn_number <= 1 || is_milestone_wrapup;
    let pruned_context = prune_task_context(task_context, include_mission);

    EditorialPlan {
        tier,
        angle,
        pace,
        include_mission,
        pruned_context,
    }
}
