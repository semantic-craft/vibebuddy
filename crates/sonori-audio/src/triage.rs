use serde::{Deserialize, Serialize};
use sonori_macos_sys::MacosHttpClient;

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
    pub angle: LeadAngle,
    pub pace: NarrativePace,
    pub include_mission: bool,
    pub pruned_context: Option<String>,
}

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
        "0 failed",
        "0 error",
        "0 errors",
        "no error",
        "no errors",
        "without error",
        "无报错",
        "无错误",
        "无异常",
        "没有报错",
        "没有错误",
        "没有异常",
        "未报错",
        "未出错",
    ] {
        scrubbed = scrubbed.replace(benign, " ");
    }
    [
        "失败",
        "报错",
        "错误",
        "阻塞",
        "卡住",
        "无法",
        "崩溃",
        "异常",
        "超时",
        "拒绝",
        "panic",
        "failed",
        "failure",
        "error:",
        "blocked",
        "timeout",
        "exception",
    ]
    .iter()
    .any(|kw| scrubbed.contains(kw))
}

fn detect_decision_signal(raw_text: &str, has_pending_context: bool) -> bool {
    if has_pending_context {
        return true;
    }
    if raw_text.contains('？') || raw_text.contains('?') {
        return true;
    }
    let lower = raw_text.to_ascii_lowercase();
    [
        "请确认",
        "等你拍板",
        "是否",
        "要不要",
        "选哪",
        "哪个方案",
        "怎么处理",
        "批准",
        "approve",
        "confirm",
        "which option",
        "should i",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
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
    let chars = trimmed.chars().count();
    let lines = trimmed.lines().filter(|l| !l.trim().is_empty()).count();

    let has_decision = detect_decision_signal(trimmed, has_pending_context);
    let has_blocker = detect_blocker_signal(trimmed);
    let is_major_milestone = !has_decision
        && !has_blocker
        && (chars >= 180
            || ["里程碑", "阶段性", "全量", "全面重构", "架构演进", "阶段总结"]
                .iter()
                .any(|kw| trimmed.contains(kw)));

    let angle = if has_decision {
        LeadAngle::DecisionFirst
    } else if has_blocker {
        LeadAngle::BlockerFirst
    } else if turn_number <= 1 || is_major_milestone {
        LeadAngle::ProgressSummary
    } else {
        LeadAngle::FindingFirst
    };

    let pace = if prepared_status || (!is_major_milestone && chars <= 80 && lines <= 2) {
        NarrativePace::Terse
    } else if chars >= 240 || lines >= 5 {
        NarrativePace::Thorough
    } else {
        NarrativePace::Conversational
    };

    // Suppress repeated Turn-1 mission recap on Turn >= 2 follow-ups unless wrapping a milestone.
    let include_mission = turn_number <= 1 || matches!(angle, LeadAngle::ProgressSummary);
    let pruned_context = prune_task_context(task_context, include_mission);

    EditorialPlan {
        angle,
        pace,
        include_mission,
        pruned_context,
    }
}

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
    let context_str = task_context.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("无");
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
            "lead_angle": {
                "type": "choice",
                "instructions": "选择最适合本条桌面简报或语音播报的开篇切入角度。",
                "criteria": {
                    "decision_first": "需要用户确认、选择方案或等待拍板的事项",
                    "finding_first": "直接给判断结论、刚完成步骤或简短应答",
                    "progress_summary": "首轮立项起步或跨多步交付的阶段性里程碑汇总",
                    "blocker_first": "包含报错、测试失败、阻塞卡点或异常风险"
                }
            },
            "pace": {
                "type": "choice",
                "instructions": "依据信息密度判断合适的叙述节奏。",
                "criteria": {
                    "terse": "一句话可说清的短应答、状态回执或单一结论",
                    "conversational": "常规同步，2 至 3 句自然口语",
                    "thorough": "多步骤、含关键细节或多项待决的复杂回报"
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
    let angle = match answers.pointer("/lead_angle/choice").and_then(|v| v.as_str())? {
        "decision_first" => LeadAngle::DecisionFirst,
        "finding_first" => LeadAngle::FindingFirst,
        "progress_summary" => LeadAngle::ProgressSummary,
        "blocker_first" => LeadAngle::BlockerFirst,
        _ => return None,
    };
    let pace = match answers.pointer("/pace/choice").and_then(|v| v.as_str())? {
        "terse" => NarrativePace::Terse,
        "conversational" => NarrativePace::Conversational,
        "thorough" => NarrativePace::Thorough,
        _ => return None,
    };
    let include_mission = answers
        .pointer("/include_mission/noul")
        .and_then(|v| v.as_f64())?
        >= 0.5;
    let pruned_context = prune_task_context(task_context, include_mission);
    Some(EditorialPlan {
        angle,
        pace,
        include_mission,
        pruned_context,
    })
}

pub fn resolve_editorial_plan_with_endpoint(
    endpoint_url: &str,
    timeout_secs: f64,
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
    match MacosHttpClient::execute(endpoint_url, "POST", &headers, &body, timeout_secs) {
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
        GEMINI_DECISIONS_URL,
        DECISION_TRIAGE_TIMEOUT_SECS,
        raw_text,
        task_context,
        prepared_status,
        speaker_title,
        decision_triage_enabled,
        gemini_api_key,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turn_two_plus_prunes_mission_and_history_for_decision_error_and_ack() {
        let ctx = "会话轮次=第3轮 | 立项初衷=重构桌面语音播报链路 | 已完成脉络=第1轮:协议定稿；第2轮:状态机 | 本轮指令=确认方案 | 执行动作=cargo test";
        let ask = plan_locally("全部单元测试跑通，是否按方案 A 合入？", Some(ctx), false);
        assert_eq!(ask.angle, LeadAngle::DecisionFirst);
        assert!(!ask.include_mission);
        assert_eq!(
            ask.pruned_context.as_deref(),
            Some("会话轮次=第3轮 | 本轮指令=确认方案 | 执行动作=cargo test")
        );

        let err = plan_locally("编译失败，host_api 结构体缺少字段。", Some(ctx), false);
        assert_eq!(err.angle, LeadAngle::BlockerFirst);
        assert!(!err.include_mission);
        assert!(!err.pruned_context.as_deref().unwrap_or("").contains("立项初衷="));

        let ack = plan_locally("已更新配置并校验通过。", Some(ctx), true);
        assert_eq!(ack.angle, LeadAngle::FindingFirst);
        assert_eq!(ack.pace, NarrativePace::Terse);
        assert!(!ack.include_mission);
    }

    #[test]
    fn turn_one_and_major_milestone_preserve_mission_context() {
        let turn1_ctx = "会话轮次=第1轮 | 立项初衷=重塑简报语气 | 本轮指令=开始调研";
        let kickoff = plan_locally("先盘点现有提示词模板和长度限制。", Some(turn1_ctx), false);
        assert_eq!(kickoff.angle, LeadAngle::ProgressSummary);
        assert!(kickoff.include_mission);
        assert!(kickoff
            .pruned_context
            .as_deref()
            .unwrap_or("")
            .contains("立项初衷=重塑简报语气"));

        let turn4_ctx = "会话轮次=第4轮 | 立项初衷=重塑简报语气 | 已完成脉络=前三轮完成协议改造";
        let milestone = plan_locally(
            "里程碑总结：四家撰稿模型的请求体改造、预分诊开关、人设语调注入以及全量离线黄金测试均已完成验证，各模块行数与无障碍指标均在预算内，整体架构演进顺利收口。",
            Some(turn4_ctx),
            false,
        );
        assert_eq!(milestone.angle, LeadAngle::ProgressSummary);
        assert!(milestone.include_mission);
        assert!(milestone
            .pruned_context
            .as_deref()
            .unwrap_or("")
            .contains("已完成脉络="));
    }

    #[test]
    fn decision_api_request_and_response_roundtrip_with_clean_fallback() {
        let ctx = "会话轮次=第3轮 | 立项初衷=重塑体验 | 已完成脉络=第1轮:A | 本轮指令=继续";
        let (url, headers, body) =
            build_decision_triage_request("gm-key", "已补齐配置，待定文案风格。", Some(ctx), "sonori");
        assert_eq!(url, GEMINI_DECISIONS_URL);
        assert!(headers.contains(&("x-goog-api-key".to_string(), "gm-key".to_string())));
        let json: serde_json::Value = serde_json::from_slice(&body).expect("valid decision json");
        assert_eq!(json["model"], "gemini-decision-1");
        assert_eq!(json["questions"]["lead_angle"]["type"], "choice");
        assert_eq!(json["questions"]["pace"]["type"], "choice");
        assert_eq!(json["questions"]["include_mission"]["type"], "noul");

        let resp = br#"{
            "answers": {
                "lead_angle": { "type": "choice", "choice": "decision_first", "confidence": 0.92 },
                "pace": { "type": "choice", "choice": "terse", "confidence": 0.89 },
                "include_mission": { "type": "noul", "noul": 0.14, "confidence": 0.91 }
            }
        }"#;
        let parsed = parse_decision_triage_response(200, resp, Some(ctx)).expect("parsed decision");
        assert_eq!(parsed.angle, LeadAngle::DecisionFirst);
        assert_eq!(parsed.pace, NarrativePace::Terse);
        assert!(!parsed.include_mission);
        assert_eq!(
            parsed.pruned_context.as_deref(),
            Some("会话轮次=第3轮 | 本轮指令=继续")
        );

        assert!(parse_decision_triage_response(500, resp, Some(ctx)).is_none());
        assert!(parse_decision_triage_response(200, b"{not json", Some(ctx)).is_none());

        let fallback = resolve_editorial_plan("已补齐验证。", Some(ctx), false, "sonori", false, None);
        assert_eq!(fallback.angle, LeadAngle::FindingFirst);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn decision_triage_live_loopback_200_and_timeout_fallback() {
        use std::io::{Read, Write};
        use std::net::{TcpListener, TcpStream};
        use std::time::{Duration, Instant};

        fn read_http_request(stream: &mut TcpStream) -> (String, Vec<u8>) {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf = Vec::new();
            let mut chunk = [0u8; 1024];
            let header_end;
            loop {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    return (String::new(), Vec::new());
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = pos + 4;
                    break;
                }
            }
            let headers = String::from_utf8_lossy(&buf[..header_end]).into_owned();
            let content_len = headers
                .lines()
                .find_map(|line| {
                    let (k, v) = line.split_once(':')?;
                    k.trim()
                        .eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse::<usize>().ok())
                        .flatten()
                })
                .unwrap_or(0);
            while buf.len() < header_end + content_len {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            let body = buf[header_end..buf.len().min(header_end + content_len)].to_vec();
            (headers, body)
        }

        let ctx = "会话轮次=第3轮 | 立项初衷=重塑播报 | 已完成脉络=第1轮:A；第2轮:B | 本轮指令=联调";
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let srv = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept client");
            let (headers, body) = read_http_request(&mut stream);
            assert!(headers.starts_with("POST /v1beta/decisions "));
            assert!(headers
                .to_ascii_lowercase()
                .contains("x-goog-api-key: gm-live-key"));
            let req_json: serde_json::Value =
                serde_json::from_slice(&body).expect("valid decision json");
            assert_eq!(req_json["model"], "gemini-decision-1");

            let resp_body = br#"{"answers":{"lead_angle":{"type":"choice","choice":"blocker_first","confidence":0.95},"pace":{"type":"choice","choice":"thorough","confidence":0.90},"include_mission":{"type":"noul","noul":0.12,"confidence":0.93}}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                resp_body.len()
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.write_all(resp_body).unwrap();
        });

        let endpoint = format!("http://127.0.0.1:{port}/v1beta/decisions");
        let live_plan = resolve_editorial_plan_with_endpoint(
            &endpoint,
            2.0,
            "普通推进说明。",
            Some(ctx),
            false,
            "sonori",
            true,
            Some("gm-live-key"),
        );
        srv.join().unwrap();
        assert_eq!(
            live_plan,
            EditorialPlan {
                angle: LeadAngle::BlockerFirst,
                pace: NarrativePace::Thorough,
                include_mission: false,
                pruned_context: Some("会话轮次=第3轮 | 本轮指令=联调".to_string()),
            }
        );

        let slow_listener = TcpListener::bind("127.0.0.1:0").expect("bind slow loopback");
        let slow_port = slow_listener.local_addr().unwrap().port();
        let slow_srv = std::thread::spawn(move || {
            let (mut stream, _) = slow_listener.accept().expect("accept slow client");
            let _ = read_http_request(&mut stream);
            std::thread::sleep(Duration::from_millis(500));
        });

        let slow_endpoint = format!("http://127.0.0.1:{slow_port}/v1beta/decisions");
        let raw_text = "普通推进说明，已完成联调。";
        let expected_local = plan_locally(raw_text, Some(ctx), false);
        let started = Instant::now();
        let timed_out_plan = resolve_editorial_plan_with_endpoint(
            &slow_endpoint,
            0.2,
            raw_text,
            Some(ctx),
            false,
            "sonori",
            true,
            Some("gm-timeout-key"),
        );
        let elapsed = started.elapsed();
        slow_srv.join().unwrap();
        assert!(
            elapsed < Duration::from_secs_f64(1.2),
            "timeout fallback took too long: {elapsed:?}"
        );
        assert_eq!(timed_out_plan, expected_local);
    }
}
